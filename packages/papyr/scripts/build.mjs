// Builds dist/: the API (index.js, compat.js and their shared chunk), the
// worker, the wasm module, the fonts and CMaps fetched on demand, and type
// declarations. Run scripts/build_wasm.sh at the repo root first.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { brotliCompressSync, constants } from "node:zlib";
import * as esbuild from "esbuild";

const pkg = new URL("..", import.meta.url).pathname;
const root = new URL("../../..", import.meta.url).pathname;
const dist = `${pkg}dist`;
if (!existsSync(`${pkg}wasm/papyr_wasm_bg.wasm`)) {
  console.error("wasm/ is missing: run scripts/build_wasm.sh at the repository root first");
  process.exit(1);
}
rmSync(dist, { recursive: true, force: true });

const common = { bundle: true, format: "esm", target: "es2022", minify: true, sourcemap: true, logLevel: "warning" };
await esbuild.build({ ...common, entryPoints: [`${pkg}src/index.ts`, `${pkg}src/compat.ts`], outdir: dist, splitting: true, chunkNames: "chunk-[hash]" });
await esbuild.build({ ...common, entryPoints: [`${pkg}src/worker.ts`], outfile: `${dist}/worker.js` });
cpSync(`${pkg}wasm/papyr_wasm_bg.wasm`, `${dist}/papyr_wasm_bg.wasm`);
cpSync(`${root}assets/fonts`, `${dist}/fonts`, { recursive: true });
cpSync(`${root}assets/cmaps`, `${dist}/cmaps`, { recursive: true });
execFileSync(`${pkg}node_modules/.bin/tsc`, ["-p", `${pkg}tsconfig.build.json`], { stdio: "inherit" });

// What a page that needs no fonts downloads before its first render.
const br = (f) => brotliCompressSync(readFileSync(f), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
const first = readdirSync(dist).filter((f) => f.endsWith(".js") || f.endsWith(".wasm")).filter((f) => f !== "compat.js");
let total = 0;
for (const f of first) {
  const size = br(`${dist}/${f}`);
  total += size;
  console.log(`${f.padEnd(24)} ${String(statSync(`${dist}/${f}`).size).padStart(9)} B  ${String(size).padStart(8)} B brotli`);
}
console.log(`first download: ${(total / 1e6).toFixed(3)} MB brotli`);
