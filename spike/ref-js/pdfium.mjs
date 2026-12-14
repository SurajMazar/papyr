// Renders the first pages of one PDF with PDFium (the @embedpdf wasm build) at
// 2x and prints one JSON line. usage: node pdfium.mjs <pdf> <out> <max>
import { readFileSync, writeFileSync } from 'node:fs';
import { createCanvas } from '@napi-rs/canvas';
import { init } from '@embedpdf/pdfium';

const [file, out, max] = process.argv.slice(2);
const wasmBinary = readFileSync(new URL('./node_modules/@embedpdf/pdfium/dist/pdfium.wasm', import.meta.url));
const lib = await init({ wasmBinary });
lib.PDFiumExt_Init();
const mod = lib.pdfium;
const malloc = (n) => (mod._malloc ? mod._malloc(n) : mod.wasmExports.malloc(n));
const heap = () => mod.HEAPU8 ?? new Uint8Array(mod.wasmExports.memory.buffer);

const bytes = readFileSync(file);
let t = performance.now();
const buf = malloc(bytes.length);
heap().set(bytes, buf);
const doc = lib.FPDF_LoadMemDocument(buf, bytes.length, '');
if (!doc) {
  console.log(JSON.stringify({ ok: false, error: `open: FPDF error ${lib.FPDF_GetLastError()}` }));
  process.exit(0);
}
const pages = lib.FPDF_GetPageCount(doc);
const openMs = performance.now() - t;
const rendered = [];
for (let i = 0; i < Math.min(Number(max), pages); i++) {
  t = performance.now();
  const page = lib.FPDF_LoadPage(doc, i);
  if (!page) { rendered.push({ page: i + 1, ms: 0, error: 'load page' }); continue; }
  const w = Math.ceil(lib.FPDF_GetPageWidthF(page) * 2), h = Math.ceil(lib.FPDF_GetPageHeightF(page) * 2);
  const bmp = lib.FPDFBitmap_Create(w, h, 1);
  lib.FPDFBitmap_FillRect(bmp, 0, 0, w, h, 0xffffffff);
  lib.FPDF_RenderPageBitmap(bmp, page, 0, 0, w, h, 0, 0x01); // FPDF_ANNOT: draw annotations; output is BGRA
  const ms = performance.now() - t;
  const ptr = lib.FPDFBitmap_GetBuffer(bmp);
  const bgra = heap().slice(ptr, ptr + w * h * 4);
  for (let p = 0; p < bgra.length; p += 4) { const b = bgra[p]; bgra[p] = bgra[p + 2]; bgra[p + 2] = b; }
  const canvas = createCanvas(w, h);
  const ctx = canvas.getContext('2d');
  const img = ctx.createImageData(w, h);
  img.data.set(bgra);
  ctx.putImageData(img, 0, 0);
  writeFileSync(`${out}/p${i + 1}.png`, canvas.toBuffer('image/png'));
  rendered.push({ page: i + 1, ms: +ms.toFixed(2), w, h });
  lib.FPDFBitmap_Destroy(bmp);
  lib.FPDF_ClosePage(page);
}
console.log(JSON.stringify({ ok: true, pages, open_ms: +openMs.toFixed(2), rendered }));
lib.FPDF_CloseDocument(doc);
