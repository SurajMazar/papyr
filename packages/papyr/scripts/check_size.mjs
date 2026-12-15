// Fails when what a page with no font needs before it renders (the API
// module, the worker and the wasm) is over the budget, in brotli bytes.
// usage: node scripts/check_size.mjs <budget bytes>
import { readFileSync, readdirSync } from "node:fs";
import { brotliCompressSync, constants } from "node:zlib";

const dist = new URL("../dist/", import.meta.url).pathname;
const budget = Number(process.argv[2]);
const files = readdirSync(dist).filter((f) => (f.endsWith(".js") || f.endsWith(".wasm")) && f !== "compat.js");
const size = (f) => brotliCompressSync(readFileSync(dist + f), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
const total = files.reduce((n, f) => n + size(f), 0);
console.log(`first download: ${total} bytes brotli (budget ${budget})`);
if (total > budget) process.exit(1);
