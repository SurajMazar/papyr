// papyr: open a PDF, render its pages and read their text, with the engine
// in a module worker. Page numbers start at 1, as in PDF.js.

import { Host, PapyrError } from "./host.js";
import type { Limits, RawPageInfo, RawRendered } from "./protocol.js";
import { Viewport, type Matrix } from "./viewport.js";

export { PapyrError, Viewport };
export type { Limits, Matrix };
export { renderTextLayer, type TextLayerOptions } from "./text-layer.js";

export interface OpenOptions {
  /** Password for an encrypted file. The empty password is always tried. */
  password?: string;
  limits?: Limits;
  /** Where the worker fetches fonts and CMaps from (`fonts/…`, `cmaps/…`).
   * Default: the directory this module was loaded from. */
  assetsUrl?: string | URL;
  /** The worker script. Default: `worker.js` next to this module. */
  workerUrl?: string | URL;
  /** Time limit for each request, in ms. A page that takes longer fails
   * with a `Timeout` error and the worker is replaced. Default 20,000. */
  timeoutMs?: number;
  /** The engine's `.wasm` file. Default: `papyr_wasm_bg.wasm` next to this module. */
  wasmUrl?: string | URL;
  /** WebAssembly memory never shrinks, so once a document's worker has grown
   * by this many bytes since opening, it is replaced after the request that
   * grew it. Default 256 MiB. */
  recycleAfterGrowthBytes?: number;
  /** Once the document has had no request for this long, its worker is
   * replaced if that gives back more than `compactSlackBytes`: a large page
   * grows the engine's memory, and only a fresh worker returns it. The next
   * request then pays for reopening the document, about the cost of
   * `openDocument`. Default 1,000 ms; 0 turns it off. */
  compactAfterIdleMs?: number;
  /** See `compactAfterIdleMs`. Default 8 MiB. */
  compactSlackBytes?: number;
}

const compiled = new Map<string, Promise<WebAssembly.Module>>();

function compile(url: string): Promise<WebAssembly.Module> {
  let module = compiled.get(url);
  if (!module) {
    module = (async () => {
      try {
        return await WebAssembly.compileStreaming(fetch(url));
      } catch {
        // Served without the application/wasm type, or streaming is missing.
        const response = await fetch(url);
        if (!response.ok) throw new PapyrError("FetchError", `could not load the engine: HTTP ${response.status}`);
        return WebAssembly.compile(await response.arrayBuffer());
      }
    })();
    module.catch(() => compiled.delete(url));
    compiled.set(url, module);
  }
  return module;
}

function defaultWasmUrl(): string {
  return new URL("./papyr_wasm_bg.wasm", import.meta.url).href;
}

/** Fetches and compiles the engine ahead of the first `openDocument`, which
 * then starts faster. Every document's worker shares the compiled engine. */
export async function preload(options: { wasmUrl?: string | URL } = {}): Promise<void> {
  await compile(new URL(options.wasmUrl ?? defaultWasmUrl(), import.meta.url).href);
}

export interface PageInfo {
  pageNumber: number;
  /** Width in points, after rotation and the crop box. */
  width: number;
  /** Height in points, after rotation and the crop box. */
  height: number;
  /** Clockwise rotation in degrees: 0, 90, 180 or 270. */
  rotation: number;
  /** The visible area in user space, `[x0, y0, x1, y1]`: PDF.js's `view`. */
  view: [number, number, number, number];
}

export interface TextItem {
  str: string;
  dir: "ltr" | "rtl" | "ttb";
  /** Advance of the item in user-space units. */
  width: number;
  /** Font size in user-space units; 0 for a `" "` item that marks a gap. */
  height: number;
  /** Font size and direction, and the baseline start, in user space. */
  transform: Matrix;
  hasEOL: boolean;
}

export interface TextContent {
  items: TextItem[];
}

export interface RenderOptions {
  /** Pixels per point. Default 1. */
  scale?: number;
  /** Background RGBA, 0–255 each. Default opaque white; `null` for transparent. */
  background?: [number, number, number, number] | null;
  /** Cancels the render: it fails with an `AbortError`. */
  signal?: AbortSignal;
  /** Overrides the document's time limit for this render. */
  timeoutMs?: number;
}

/** Opens a PDF from bytes, a Blob, or a URL to fetch. */
export async function openDocument(
  source: Uint8Array | ArrayBuffer | Blob | string | URL,
  options: OpenOptions = {},
): Promise<PapyrDocument> {
  const [data, module] = await Promise.all([
    toBytes(source),
    compile(new URL(options.wasmUrl ?? defaultWasmUrl(), import.meta.url).href).catch(() => undefined),
  ]);
  const host = new Host({
    module,
    recycleAfterGrowthBytes: options.recycleAfterGrowthBytes ?? 256 * 1024 * 1024,
    compactAfterIdleMs: options.compactAfterIdleMs ?? 1000,
    compactSlackBytes: options.compactSlackBytes ?? 8 * 1024 * 1024,
    data,
    password: options.password,
    limits: options.limits,
    assetsUrl: new URL(options.assetsUrl ?? "./", import.meta.url).href,
    workerUrl: options.workerUrl ?? new URL("./worker.js", import.meta.url),
    timeoutMs: options.timeoutMs ?? 20_000,
  });
  try {
    const { pageCount } = await host.open();
    return new PapyrDocument(host, pageCount);
  } catch (e) {
    host.destroy();
    throw e;
  }
}

async function toBytes(source: Uint8Array | ArrayBuffer | Blob | string | URL): Promise<Uint8Array> {
  if (source instanceof Uint8Array) return source;
  if (source instanceof ArrayBuffer) return new Uint8Array(source);
  if (typeof Blob !== "undefined" && source instanceof Blob) return new Uint8Array(await source.arrayBuffer());
  const response = await fetch(source as string | URL);
  if (!response.ok) throw new PapyrError("FetchError", `could not load the PDF: HTTP ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

export class PapyrDocument {
  private readonly pages = new Map<number, Promise<PageInfo>>();

  /** @internal */
  constructor(
    private readonly host: Host,
    /** Number of pages. */
    readonly pageCount: number,
  ) {}

  /** How many times the worker had to be replaced after a time-out or crash. */
  get workerRestarts(): number {
    return this.host.restarts;
  }

  /** How many times the worker was replaced to give back memory. */
  get workerRecycles(): number {
    return this.host.recycles;
  }

  /** Bytes of WebAssembly memory the engine held after its last request.
   * It never shrinks, so it is also the most the engine has needed since its
   * worker started; a recycled worker starts again from the open. */
  get engineMemoryBytes(): number {
    return this.host.memory;
  }

  /** Bytes of `engineMemoryBytes` the engine was using after its last
   * request: its caches and the open document. The rest is room a large page
   * needed, which the worker gives back once the document is idle. */
  get engineHeapBytes(): number {
    return this.host.heap;
  }

  /** Size, rotation and visible area of a page. */
  getPage(pageNumber: number): Promise<PageInfo> {
    const index = this.index(pageNumber);
    let info = this.pages.get(index);
    if (!info) {
      info = (this.host.run({ op: "page", index }) as Promise<RawPageInfo>).then((raw) => ({ pageNumber, ...raw }));
      info.catch(() => this.pages.delete(index));
      this.pages.set(index, info);
    }
    return info;
  }

  /** The viewport for a page at `scale`, as PDF.js's `page.getViewport`. */
  async getViewport(pageNumber: number, scale = 1, rotation?: number): Promise<Viewport> {
    const page = await this.getPage(pageNumber);
    return new Viewport({ view: page.view, scale, rotation: rotation ?? page.rotation });
  }

  /** Renders a page to `ImageData` (RGBA, not premultiplied). */
  async render(pageNumber: number, options: RenderOptions = {}): Promise<ImageData> {
    const index = this.index(pageNumber);
    const bg = options.background === undefined ? [255, 255, 255, 255] : (options.background ?? [0, 0, 0, 0]);
    const raw = (await this.host.run(
      { op: "render", index, scale: options.scale ?? 1, background: bg as [number, number, number, number] },
      options.timeoutMs,
      options.signal,
    )) as RawRendered;
    return new ImageData(new Uint8ClampedArray(raw.data), raw.width, raw.height);
  }

  /** Renders a page into `canvas`, sizing the canvas to the bitmap. */
  async renderToCanvas(
    pageNumber: number,
    canvas: HTMLCanvasElement | OffscreenCanvas,
    options: RenderOptions = {},
  ): Promise<ImageData> {
    const image = await this.render(pageNumber, options);
    canvas.width = image.width;
    canvas.height = image.height;
    const ctx = canvas.getContext("2d") as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
    if (!ctx) throw new PapyrError("CanvasError", "could not get a 2D context");
    ctx.putImageData(image, 0, 0);
    return image;
  }

  /** The page's text, grouped into items as PDF.js's `getTextContent`. */
  getTextContent(pageNumber: number, options: { timeoutMs?: number; signal?: AbortSignal } = {}): Promise<TextContent> {
    const index = this.index(pageNumber);
    return this.host.run({ op: "text", index }, options.timeoutMs, options.signal) as Promise<TextContent>;
  }

  /** Ends the worker and frees the document. */
  destroy(): void {
    this.host.destroy();
  }

  private index(pageNumber: number): number {
    if (!Number.isInteger(pageNumber) || pageNumber < 1 || pageNumber > this.pageCount) {
      throw new PapyrError("PageOutOfRange", `page ${pageNumber} is not between 1 and ${this.pageCount}`);
    }
    return pageNumber - 1;
  }
}
