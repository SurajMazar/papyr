# papyr

papyr is a PDF engine in Rust, compiled to WebAssembly and run in a web
worker. It is meant as a drop-in alternative to PDF.js for the parts most apps
use: open a file, count pages, render a page, read its text. It is
memory-safe, it draws pages off the main thread, and it never loads fonts into
the browser.

**Status: phase 2, text.** `papyr-core` opens a PDF, reads page sizes,
renders pages to RGBA and extracts text in the shape of PDF.js's
`getTextContent`, over
[hayro](https://github.com/LaurenzV/hayro) ([ADR-0001](docs/adr/0001-build-on-hayro.md)
says why). There is no browser package yet. The rest of the road is in
[docs/plan.md](docs/plan.md).

## Using papyr-core

```rust
use papyr_core::{Document, OpenOptions, RenderOptions};

let bytes = std::fs::read("invoice.pdf")?;
let mut doc = Document::open(bytes, &OpenOptions::default())?;
for i in 0..doc.page_count() {
    let page = doc.page(i)?; // width and height in points, rotation in degrees
    let bitmap = doc.render(i, &RenderOptions { scale: 2.0, ..Default::default() })?;
    // bitmap.data is straight RGBA8, rows top to bottom: what ImageData takes.
    let text = doc.text(i)?; // items like PDF.js's getTextContent
    println!("{}", text.to_plain());
}
```

What it adds on top of hayro:

- **Typed errors**: not a PDF, password required, wrong password, malformed or
  unsupported encryption, page out of range, limit exceeded.
- **Limits checked before the work they guard**: file size, bitmap pixels and
  scale, so a hostile file cannot ask for a 100,000 × 100,000 bitmap.
- **Panic recovery**: if the engine panics on a page, `render` returns
  `Error::Internal`, the render cache is rebuilt, and other pages still render.
- **Cancellation** between renders, with a `CancelToken`. hayro cannot stop a
  page part-way, so a viewer stops a running render by ending its worker.
- **One render cache per document**, so fonts and glyphs are parsed once.
- **Text extraction** that groups glyphs into items, spaces and line ends with
  PDF.js's rules, including its ligature normalisation and right-to-left
  reordering. On the corpus it matches PDF.js on 0.989 of characters and
  0.985 of words ([plan](docs/plan.md#phase-2-status-2026-12-14)).

A `Document` is not `Send`: use it on one thread, such as a web worker.

### The command line

```bash
cargo run --release -p papyr-cli -- info file.pdf
cargo run --release -p papyr-cli -- render file.pdf --pages 1-3 --scale 2 --out pages/
cargo run --release -p papyr-cli -- text file.pdf --pages 1
```

### Checks

`cargo test --workspace` runs the unit tests. On the 540-file spike corpus,
`scripts/check_papyr.py` compares papyr with raw hayro: the same files open, the
same page counts, and every rendered page pixel-identical. After
`run_spike.py --engines pdfjstext,papyrtext`, `scripts/compare_text.py` scores
papyr's text against PDF.js. Fuzzing is in
[fuzz/README.md](fuzz/README.md).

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

cargo build --release -p papyr-cli
python3 -I scripts/run_spike.py --engines papyr --jobs 1
python3 -I scripts/check_papyr.py           # papyr against raw hayro
```

## Licence

MIT OR Apache-2.0, at your option, except the parts ported from PDF.js,
which are Apache-2.0 only: [NOTICE](NOTICE) lists them.
