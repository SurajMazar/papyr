// A PDF.js-shaped layer over papyr, for the calls most apps make:
// getDocument → numPages, getPage → getViewport, render, getTextContent.
// Swap `import * as pdfjs from "pdfjs-dist"` for this module and those calls
// keep working. Anything else PDF.js offers (annotations, outlines, forms,
// printing, streaming loads) is not here.

import { openDocument, PapyrDocument, PapyrError, Viewport, type Matrix, type OpenOptions, type TextContent } from "./index.js";

export { Viewport as PageViewport };

/** PDF.js's error for a missing or wrong password (`code` 1 or 2). */
export class PasswordException extends Error {
  constructor(message: string, readonly code: 1 | 2) {
    super(message);
    this.name = "PasswordException";
  }
}

export class InvalidPDFException extends Error {
  constructor(message: string) {
    super(message);
    this.name = "InvalidPDFException";
  }
}

export class RenderingCancelledException extends Error {
  constructor(message: string, readonly extraDelay = 0) {
    super(message);
    this.name = "RenderingCancelledException";
  }
}

export const PasswordResponses = { NEED_PASSWORD: 1, INCORRECT_PASSWORD: 2 } as const;

/** Accepted so that code setting `GlobalWorkerOptions.workerSrc` keeps
 * running; papyr's worker is found next to this module, or by the
 * `papyrWorkerUrl` option of `getDocument`. */
export const GlobalWorkerOptions: { workerSrc: string; workerPort: unknown } = { workerSrc: "", workerPort: null };

export type DocumentSource =
  | string
  | URL
  | Uint8Array
  | ArrayBuffer
  | {
      url?: string | URL;
      data?: Uint8Array | ArrayBuffer;
      password?: string;
      /** papyr: where fonts and CMaps are fetched from. */
      papyrAssetsUrl?: string | URL;
      /** papyr: the worker script. */
      papyrWorkerUrl?: string | URL;
      /** papyr: time limit for each request, in ms. */
      papyrTimeoutMs?: number;
      [option: string]: unknown;
    };

export interface PDFDocumentLoadingTask {
  promise: Promise<PDFDocumentProxy>;
  destroy(): Promise<void>;
}

function translate(e: unknown): unknown {
  if (e instanceof PapyrError) {
    if (e.name === "PasswordRequired") return new PasswordException(e.message, 1);
    if (e.name === "WrongPassword") return new PasswordException(e.message, 2);
    if (e.name === "InvalidPdf") return new InvalidPDFException(e.message);
    if (e.name === "AbortError") return new RenderingCancelledException("Rendering cancelled.");
  }
  return e;
}

export function getDocument(src: DocumentSource): PDFDocumentLoadingTask {
  let source: Uint8Array | ArrayBuffer | string | URL;
  const options: OpenOptions = {};
  if (typeof src === "string" || src instanceof URL || src instanceof Uint8Array || src instanceof ArrayBuffer) {
    source = src;
  } else {
    const s = src.data ?? src.url;
    if (s === undefined) throw new Error("getDocument needs `url` or `data`");
    source = s;
    options.password = src.password;
    options.assetsUrl = src.papyrAssetsUrl;
    options.workerUrl = src.papyrWorkerUrl;
    options.timeoutMs = src.papyrTimeoutMs;
  }
  let doc: PapyrDocument | undefined;
  let destroyed = false;
  const promise = openDocument(source, options).then(
    (d) => {
      doc = d;
      if (destroyed) d.destroy();
      return new PDFDocumentProxy(d);
    },
    (e) => {
      throw translate(e);
    },
  );
  return {
    promise,
    async destroy() {
      destroyed = true;
      doc?.destroy();
    },
  };
}

export class PDFDocumentProxy {
  /** @internal */
  constructor(readonly papyr: PapyrDocument) {}

  get numPages(): number {
    return this.papyr.pageCount;
  }

  async getPage(pageNumber: number): Promise<PDFPageProxy> {
    try {
      const info = await this.papyr.getPage(pageNumber);
      return new PDFPageProxy(this.papyr, pageNumber, info.rotation, info.view);
    } catch (e) {
      throw translate(e);
    }
  }

  async cleanup(): Promise<void> {}

  async destroy(): Promise<void> {
    this.papyr.destroy();
  }
}

export interface GetViewportParameters {
  scale: number;
  rotation?: number;
  offsetX?: number;
  offsetY?: number;
  dontFlip?: boolean;
}

export interface RenderParameters {
  canvasContext: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
  viewport: Viewport;
  /** An extra transform, usually `[dpr, 0, 0, dpr, 0, 0]` for sharp text on
   * high-density screens. Only its scale is used. */
  transform?: Matrix | number[] | null;
  /** CSS colour drawn under the page; default white. */
  background?: string;
}

export interface RenderTask {
  promise: Promise<void>;
  cancel(extraDelay?: number): void;
}

export class PDFPageProxy {
  /** @internal */
  constructor(
    private readonly doc: PapyrDocument,
    readonly pageNumber: number,
    /** The page's own rotation, in degrees. */
    readonly rotate: number,
    /** The visible area in user space. */
    readonly view: [number, number, number, number],
  ) {}

  getViewport({ scale, rotation = this.rotate, offsetX = 0, offsetY = 0, dontFlip = false }: GetViewportParameters): Viewport {
    return new Viewport({ view: this.view, scale, rotation, offsetX, offsetY, dontFlip });
  }

  render({ canvasContext: ctx, viewport, transform, background }: RenderParameters): RenderTask {
    const controller = new AbortController();
    const extra = transform ? Math.hypot(transform[0] ?? 1, transform[1] ?? 0) : 1;
    const promise = (async () => {
      const image = await this.doc.render(this.pageNumber, {
        scale: viewport.scale * extra,
        background: background ? null : [255, 255, 255, 255],
        signal: controller.signal,
      });
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      const turn = (((viewport.rotation - this.rotate) % 360) + 360) % 360;
      const offsetX = viewport.offsetX * extra;
      const offsetY = viewport.offsetY * extra;
      if (background) {
        ctx.fillStyle = background;
        ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      }
      if (turn === 0 && !background) {
        ctx.putImageData(image, Math.round(offsetX), Math.round(offsetY));
      } else {
        // putImageData ignores transforms and blending, so draw a bitmap.
        const bitmap = await createImageBitmap(image);
        const { width: w, height: h } = image;
        ctx.translate(offsetX, offsetY);
        if (turn === 90) ctx.transform(0, 1, -1, 0, h, 0);
        else if (turn === 180) ctx.transform(-1, 0, 0, -1, w, h);
        else if (turn === 270) ctx.transform(0, -1, 1, 0, 0, w);
        ctx.drawImage(bitmap, 0, 0);
        bitmap.close();
      }
      ctx.restore();
    })().catch((e) => {
      throw translate(e);
    });
    return { promise, cancel: () => controller.abort() };
  }

  async getTextContent(): Promise<TextContent & { styles: Record<string, never>; lang: null }> {
    try {
      const content = await this.doc.getTextContent(this.pageNumber);
      const items = content.items.map((item) => ({ ...item, fontName: "" }));
      return { items, styles: {}, lang: null };
    } catch (e) {
      throw translate(e);
    }
  }

  cleanup(): boolean {
    return true;
  }
}
