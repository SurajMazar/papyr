// Renders the first pages of one PDF with pdf.js at 2x and prints one JSON
// line, in the same shape as hayro-bench. usage: node pdfjs.mjs <pdf> <out> <max>
import { readFileSync, writeFileSync } from 'node:fs';
import { createCanvas } from '@napi-rs/canvas';
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';

const [file, out, max] = process.argv.slice(2);
const base = new URL('./node_modules/pdfjs-dist/', import.meta.url).pathname;
const data = new Uint8Array(readFileSync(file));

let t = performance.now();
let doc;
try {
  doc = await getDocument({
    data, verbosity: 0, isEvalSupported: false,
    cMapUrl: `${base}cmaps/`, cMapPacked: true,
    standardFontDataUrl: `${base}standard_fonts/`, wasmUrl: `${base}wasm/`, iccUrl: `${base}iccs/`,
  }).promise;
} catch (e) {
  console.log(JSON.stringify({ ok: false, error: `open: ${e?.name}: ${e?.message}`.slice(0, 200) }));
  process.exit(0);
}
const openMs = performance.now() - t;
const rendered = [];
for (let i = 1; i <= Math.min(Number(max), doc.numPages); i++) {
  t = performance.now();
  try {
    const page = await doc.getPage(i);
    const vp = page.getViewport({ scale: 2 });
    const canvas = createCanvas(Math.ceil(vp.width), Math.ceil(vp.height));
    await page.render({ canvas, canvasContext: canvas.getContext('2d'), viewport: vp }).promise;
    const ms = performance.now() - t;
    writeFileSync(`${out}/p${i}.png`, canvas.toBuffer('image/png'));
    rendered.push({ page: i, ms: +ms.toFixed(2), w: canvas.width, h: canvas.height });
    page.cleanup();
  } catch (e) {
    rendered.push({ page: i, ms: +(performance.now() - t).toFixed(2), error: String(e?.message).slice(0, 120) });
  }
}
console.log(JSON.stringify({ ok: true, pages: doc.numPages, open_ms: +openMs.toFixed(2), rendered }));
process.exit(0);
