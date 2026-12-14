// Renders the first pages of one PDF with hayro compiled to wasm, under Node,
// and prints one JSON line. Timing only: no PNG is written.
// usage: node hayro-wasm.mjs <pdf> <out> <max>
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const [file, , max] = process.argv.slice(2);
const { Doc } = createRequire(import.meta.url)('../../results/size/hayro-node/hayro_wasm.js');
const data = readFileSync(file);
let t = performance.now();
let doc;
try {
  doc = Doc.open(data);
} catch (e) {
  console.log(JSON.stringify({ ok: false, error: `open: ${String(e?.message ?? e).slice(0, 160)}` }));
  process.exit(0);
}
const pages = doc.page_count();
const openMs = performance.now() - t;
const rendered = [];
for (let i = 0; i < Math.min(Number(max), pages); i++) {
  t = performance.now();
  try {
    const out = doc.render(i, 2);
    const v = new DataView(out.buffer, out.byteOffset);
    rendered.push({ page: i + 1, ms: +(performance.now() - t).toFixed(2), w: v.getUint32(0, true), h: v.getUint32(4, true) });
  } catch (e) {
    rendered.push({ page: i + 1, ms: +(performance.now() - t).toFixed(2), error: 'trap' });
  }
}
console.log(JSON.stringify({ ok: true, pages, open_ms: +openMs.toFixed(2), rendered }));
