# papyr

papyr is a PDF engine in Rust, compiled to WebAssembly and run in a web
worker. It is meant as a drop-in alternative to PDF.js for the parts most apps
use: open a file, count pages, render a page, read its text. It is
memory-safe, it draws pages off the main thread, and it never loads fonts into
the browser.

**Status: phase 0, a spike.** There is no library yet. The spike measured
whether to write the engine, wrap PDFium, or build on
[hayro](https://github.com/LaurenzV/hayro); the answer is hayro, with the
numbers in [ADR-0001](docs/adr/0001-build-on-hayro.md). The rest of the road is
in [docs/plan.md](docs/plan.md).

## Reproducing the spike

Needs Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli`
0.2.130, binaryen (`wasm-opt`), brotli, Node 20+ and Python 3 with numpy and
Pillow.

```bash
scripts/fetch_corpus.sh                     # public PDFs into corpus/, plus the manifest
cargo build --release -p hayro-bench -p parse-bench
cargo build --profile wasm --target wasm32-unknown-unknown -p hayro-wasm
wasm-bindgen --target nodejs --out-dir results/size/hayro-node target/wasm32-unknown-unknown/wasm/hayro_wasm.wasm
(cd spike/ref-js && npm ci)
python3 -I scripts/run_spike.py --jobs 1    # every engine on every file
python3 -I scripts/compare.py               # pixel comparison with pdf.js
python3 -I scripts/timings.py               # timing table
```

## Licence

MIT OR Apache-2.0, at your option.
