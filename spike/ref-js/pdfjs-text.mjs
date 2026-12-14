// Extracts the text of the first pages of one PDF with pdf.js's
// getTextContent and writes <out>/text.json; prints one JSON line in the
// spike's shape. usage: node pdfjs-text.mjs <pdf> <out> <max>
//
// text.json: {"pages":[{"page":1,"items":[{"str","dir","w","h","t":[6],"eol","font"}]}]}
import { readFileSync, writeFileSync } from 'node:fs';
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';

const [file, out, max] = process.argv.slice(2);
const base = new URL('./node_modules/pdfjs-dist/', import.meta.url).pathname;
const data = new Uint8Array(readFileSync(file));
const r = (x) => Math.round(x * 100) / 100;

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
const pages = [], rendered = [];
for (let i = 1; i <= Math.min(Number(max), doc.numPages); i++) {
  t = performance.now();
  try {
    const page = await doc.getPage(i);
    const tc = await page.getTextContent();
    const items = tc.items.filter((it) => 'str' in it).map((it) => ({
      str: it.str, dir: it.dir, w: r(it.width), h: r(it.height),
      t: it.transform.map(r), eol: it.hasEOL, font: it.fontName,
    }));
    pages.push({ page: i, items });
    rendered.push({ page: i, ms: +(performance.now() - t).toFixed(2), items: items.length });
    page.cleanup();
  } catch (e) {
    rendered.push({ page: i, ms: +(performance.now() - t).toFixed(2), error: String(e?.message).slice(0, 120) });
  }
}
writeFileSync(`${out}/text.json`, JSON.stringify({ pages }));
console.log(JSON.stringify({ ok: true, pages: doc.numPages, open_ms: +openMs.toFixed(2), rendered }));
process.exit(0);
