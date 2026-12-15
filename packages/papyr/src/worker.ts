// The module worker: owns the WebAssembly engine and one open document.
// Fonts and CMaps the document needs are fetched from the package's assets the
// first time a page asks for them.

import init, { PdfDocument, heapBytes, type InitOutput } from "../wasm/papyr_wasm.js";
import type { Envelope, RawPageInfo, RawRendered, Reply, Request } from "./protocol.js";

// The worker's global scope. The full `webworker` types clash with `dom` in
// one TypeScript project, so declare only what is used.
declare const self: {
  onmessage: ((event: MessageEvent<Envelope>) => void) | null;
  postMessage(message: Reply, transfer: Transferable[]): void;
};

let doc: PdfDocument | undefined;
let assetsUrl = "";
/** Pages of the open document whose fonts and CMaps are all supplied. */
let prepared = new Set<number>();
let engine: Promise<InitOutput> | undefined;

/** Starts the engine, from the page's compiled module when it sent one. */
function start(module?: WebAssembly.Module): Promise<InitOutput> {
  engine ??= init({ module_or_path: module ?? new URL("./papyr_wasm_bg.wasm", import.meta.url) });
  return engine;
}

/** Asset files already fetched, by path; shared across reopenings. */
const assets = new Map<string, Promise<Uint8Array>>();

function fetchAsset(path: string): Promise<Uint8Array> {
  let pending = assets.get(path);
  if (!pending) {
    pending = fetch(new URL(path, assetsUrl)).then(async (r) => {
      if (!r.ok) throw named("AssetError", `could not load ${path}: HTTP ${r.status}`);
      return new Uint8Array(await r.arrayBuffer());
    });
    pending.catch(() => assets.delete(path));
    assets.set(path, pending);
  }
  return pending;
}

/** Supplies everything the page needs. A CMap can build on another, so ask
 * until nothing is missing; the bound stops a loop if an asset is wrong. */
async function prepare(d: PdfDocument, index: number): Promise<void> {
  if (prepared.has(index)) return;
  for (let round = 0; round < 4; round++) {
    const needs = d.needs(index);
    if (needs.length === 0) {
      prepared.add(index);
      return;
    }
    const files = await Promise.all(needs.map(fetchAsset));
    needs.forEach((path, i) => d.supply(path, files[i]!));
  }
}

function named(name: string, message: string): Error {
  const e = new Error(message);
  e.name = name;
  return e;
}

function current(): PdfDocument {
  if (!doc) throw named("NotOpen", "no document is open");
  return doc;
}

async function handle(req: Request): Promise<{ result: unknown; transfer: Transferable[] }> {
  await start(req.op === "open" ? req.module : undefined);
  switch (req.op) {
    case "open": {
      assetsUrl = req.assetsUrl;
      doc?.free();
      doc = undefined;
      prepared = new Set();
      const l = req.limits ?? {};
      doc = new PdfDocument(req.data, req.password ?? null, l.maxFileBytes ?? null, l.maxRenderPixels ?? null, l.maxScale ?? null);
      return { result: { pageCount: doc.pageCount() }, transfer: [] };
    }
    case "page": {
      const [width, height, rotation, x0, y0, x1, y1] = current().pageInfo(req.index);
      const info: RawPageInfo = { width: width!, height: height!, rotation: rotation!, view: [x0!, y0!, x1!, y1!] };
      return { result: info, transfer: [] };
    }
    case "render": {
      const d = current();
      await prepare(d, req.index);
      const page = d.render(req.index, req.scale, new Uint8Array(req.background));
      const pixels = page.takeData();
      const out: RawRendered = { width: page.width, height: page.height, data: pixels.buffer as ArrayBuffer };
      page.free();
      return { result: out, transfer: [out.data] };
    }
    case "text": {
      const d = current();
      await prepare(d, req.index);
      return { result: JSON.parse(d.text(req.index)), transfer: [] };
    }
  }
}

self.onmessage = async (event: MessageEvent<Envelope>) => {
  const { id, ...req } = event.data;
  let reply: Reply;
  let transfer: Transferable[] = [];
  try {
    const out = await handle(req as Request);
    const memory = (await start()).memory.buffer.byteLength;
    reply = { id, ok: true, result: out.result, memory, heap: heapBytes() };
    transfer = out.transfer;
  } catch (e) {
    const err = e instanceof Error ? e : new Error(String(e));
    // A wasm trap (an engine panic, or running out of memory) leaves the
    // module unusable; the host starts a new worker.
    const fatal = e instanceof WebAssembly.RuntimeError;
    const name = fatal ? "EngineCrashed" : err.name;
    reply = { id, ok: false, error: { name, message: err.message }, fatal };
  }
  self.postMessage(reply, transfer);
};
