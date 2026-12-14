// Writes crates/papyr-core/tests/fixtures/bidi-cases.tsv: random strings
// mixing Latin, Hebrew, Arabic, digits, marks and punctuation, each with the
// output of PDF.js's own bidi() (pdfjs-dist 6.5.438, lifted from the worker
// as-is). papyr's port is tested against them. usage: node scripts/gen_bidi_cases.mjs
import { readFileSync, writeFileSync } from 'node:fs';

const worker = readFileSync(new URL('../spike/ref-js/node_modules/pdfjs-dist/legacy/build/pdf.worker.mjs', import.meta.url), 'utf8');
const start = worker.indexOf('const baseTypes = [');
const end = worker.indexOf('\n}\n', worker.indexOf('function bidi(str, startLevel = -1, vertical = false)', start)) + 3;
const bidi = new Function('warn', worker.slice(start, end) + '\nreturn bidi;')(() => {});

const pools = ['abcXYZ', 'אבגדהוזחטש', 'ابتثجحخدذرزسشصضطظعغفقكلمنهوي', '0123456789', '٠١٢٣٤٥٦٧٨٩', ' ', '.,:-+/$%#()<>[]!?', 'ְִًَِ', 'ﺍﺑﺗﻻﻼ'];
let seed = 7;
const rand = (n) => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n);
const rows = [];
for (let k = 0; k < 5000; k++) {
  const len = 1 + rand(24);
  let s = '';
  for (let i = 0; i < len; i++) { const p = pools[rand(pools.length)]; s += p[rand(p.length)]; }
  const r = bidi(s, -1, false);
  rows.push(`${s}\t${r.str}\t${r.dir}`);
}
writeFileSync(new URL('../crates/papyr-core/tests/fixtures/bidi-cases.tsv', import.meta.url), rows.join('\n') + '\n');
console.log(rows.length, 'cases;', rows.filter((r) => r.endsWith('rtl')).length, 'rtl');
