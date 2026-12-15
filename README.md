# papyr

papyr is a PDF engine in Rust, compiled to WebAssembly and run in a web
worker. It is meant as a drop-in alternative to PDF.js for the parts most apps
use: open a file, count pages, render a page, read its text. It is
memory-safe, it draws pages off the main thread, and it never loads fonts into
the browser.

**Status: 0.1.0.** Three packages, all named `papyr-pdf`, because `papyr`
was taken on both registries:

| Package | What it is |
|---|---|
| [`papyr-pdf`](https://www.npmjs.com/package/papyr-pdf) (npm) | The browser package: the engine in a module worker, a TypeScript API and a PDF.js-shaped compat layer |
| [`papyr-pdf`](https://crates.io/crates/papyr-pdf) (crates.io) | The Rust library: open, render and extract text, with typed errors and limits |
| [`papyr-pdf-cli`](https://crates.io/crates/papyr-pdf-cli) (crates.io) | A command line, `papyr-pdf`: page info, PNG rendering, text |

The engine underneath is [hayro](https://github.com/LaurenzV/hayro)
([ADR-0001](docs/adr/0001-build-on-hayro.md) says why). The npm package is
built from a copy of hayro in [`vendor/`](vendor/README.md) with changes not
yet upstream: images decoded at the size they are drawn, bounded soft-mask
memory, BrotliDecode, and a guard against recursive Type 3 glyphs. The crates
on crates.io use hayro from crates.io. papyr adds limits,
cancellation and recovery, text extraction that matches PDF.js, lazily loaded
fonts and CMaps, and the worker host. Try the
[demo viewer](https://surajmazar.github.io/papyr/). How it got here is in
[docs/plan.md](docs/plan.md); what changed in each release is in
[CHANGELOG.md](CHANGELOG.md).

## Using the browser package

```bash
npm install papyr-pdf
```

```ts
import { openDocument, renderTextLayer } from "papyr-pdf";

const doc = await openDocument("/invoice.pdf"); // or bytes, an ArrayBuffer or a Blob
const page = await doc.getPage(1); // width, height, rotation, view
await doc.renderToCanvas(1, canvas, { scale: 2 }); // or doc.render(1) for ImageData
const text = await doc.getTextContent(1); // items like PDF.js's getTextContent
renderTextLayer({ container, textContent: text, viewport: await doc.getViewport(1, 2) });
doc.destroy();
```

Code written for PDF.js can switch its import instead:

```ts
import { getDocument } from "papyr-pdf/compat"; // was: from "pdfjs-dist"

const pdf = await getDocument({ url, password }).promise;
const page = await pdf.getPage(1);
const viewport = page.getViewport({ scale: 1.5 });
await page.render({ canvasContext: ctx, viewport }).promise;
const { items } = await page.getTextContent();
```

The compat layer covers those calls and PDF.js's password and invalid-file
errors. Annotations, outlines, forms, printing and streaming loads are not in
it.

How it behaves:

- **Off the main thread.** The engine runs in a module worker, one per open
  document. Pixels come back as a transferred buffer.
- **Fonts and CMaps load on demand.** The first download is the API, the
  worker and the wasm: about 0.86 MB brotli. A page that uses one of the
  standard 14 fonts without embedding it fetches that font (20–40 KB); a page
  with CJK text in a predefined encoding fetches that CMap. Serve the
  package's `dist/` folder as it is, or point `assetsUrl` at a copy.
- **A time limit per request** (20 s by default, `timeoutMs`). A page that
  takes longer fails with a `Timeout` error; the worker is replaced and the
  document reopened, so other pages keep working. The same happens if the
  engine crashes.
- **Bounded memory.** The engine's memory stops at 2 GiB: a page that needs
  more fails with `EngineCrashed` and the worker is replaced, instead of the
  tab running out of memory. WebAssembly memory never shrinks, so a worker
  that has grown by 256 MiB since its document opened
  (`recycleAfterGrowthBytes`) is replaced after the request that grew it.
- **Memory given back when idle.** After a second with no requests
  (`compactAfterIdleMs`), a worker holding more than 8 MiB
  (`compactSlackBytes`) beyond what the engine is using is replaced with a
  fresh one, so a document's memory drops back to its open size between
  bursts of rendering. `engineHeapBytes` reports what the engine is using.
- **One download of the engine.** The page fetches and compiles the wasm
  once and hands it to every worker, including replacements. Call
  `preload()` early to have it ready before the first `openDocument`, and
  `wasmUrl` to serve it from elsewhere.
- **Markup without appearances.** Highlight, underline and strike-out
  annotations that have no appearance stream are drawn as PDF.js draws them;
  hayro draws only appearance streams.
- **Cancelling** with an `AbortSignal`, or `renderTask.cancel()` in compat.
- Errors carry a `name`: `InvalidPdf`, `PasswordRequired`, `WrongPassword`,
  `UnsupportedEncryption`, `LimitExceeded`, `PageOutOfRange`, `Timeout`,
  `AbortError`, `EngineCrashed`.

Speed in Chrome, against pdf.js 6.5 in the same browser (two runs each,
`node packages/papyr/bench/run.mjs --channel chrome <files>` with
`scripts/serve.mjs` running):

| | papyr | pdf.js |
|---|---|---|
| tracemonkey, 14 pages: open | 7–10 ms | 68–69 ms |
| first page | 21–22 ms | 44–47 ms |
| later pages, median | 17 ms | 21–26 ms |
| all pages | 332–344 ms | 532–536 ms |
| TAMReview, 23 pages: open | 10–11 ms | 67–69 ms |
| first page | 22 ms | 62–63 ms |
| later pages, median | 12 ms | 17 ms |
| all pages | 292–303 ms | 531–533 ms |

One laptop, two files, December 2026; Firefox and Safari not measured yet.

To build and try it:

```bash
scripts/build_wasm.sh            # needs wasm-bindgen-cli 0.2.130, wasm-opt, brotli
cd packages/papyr && npm ci && npm run build
node scripts/serve.mjs           # then open http://127.0.0.1:8737/packages/papyr/demo/
npx playwright test              # browser tests in Chromium, Firefox and WebKit
```

## Using papyr-pdf

```bash
cargo add papyr-pdf
```

```rust
use papyr_pdf::{Document, OpenOptions, RenderOptions};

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
cargo install papyr-pdf-cli
papyr-pdf info file.pdf
papyr-pdf render file.pdf --pages 1-3 --scale 2 --out pages/
papyr-pdf text file.pdf --pages 1
```

### Checks

`cargo test --workspace` runs the unit tests. On the 540-file spike corpus,
`scripts/check_papyr.py` compares papyr with raw hayro: the same files open, the
same page counts, and every rendered page pixel-identical. After
`run_spike.py --engines pdfjstext,papyrtext`, `scripts/compare_text.py` scores
papyr's text against PDF.js. Fuzzing is in
[fuzz/README.md](fuzz/README.md).

### Comparing with PDF.js

`packages/papyr/compare/` is a page that renders the same PDFs with papyr and
with PDF.js in the browser and compares their speed, memory and failures, file
by file, with both engines' first page side by side. It loads 22 sample files
from the corpus, and you can drop in your own; they stay in the browser.

```bash
scripts/fetch_corpus.sh                       # the sample PDFs
(cd spike/ref-js && npm ci)                   # PDF.js 6.5
(cd packages/papyr && npm ci && npm run build)
node packages/papyr/scripts/serve.mjs 8791 /packages/papyr/compare/
```

To watch the difference rather than measure it, open
http://127.0.0.1:8791/packages/papyr/compare/race.html: pick a file, press
Start, and both engines draw its pages into two columns, each under a running
clock, with the memory each engine holds once it is done. Keep the tab in
front; a hidden tab slows PDF.js far more than papyr. Chrome answers a memory
measurement at its next garbage collection, which can take a minute;
`node packages/papyr/scripts/race.mjs` opens the page in a Chrome that
answers at once.

Then open http://127.0.0.1:8791/. The server sends the cross-origin isolation
headers the page needs to measure memory.

`node packages/papyr/scripts/compare.mjs` runs every sample in Chrome and
saves the results in `results/`. With `--process-memory`, each engine renders
each file alone in a fresh Chrome while the script samples the memory of all
Chrome's processes; this counts decoded images and canvas pixels, which the
page's own measurement cannot see.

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

cargo build --release -p papyr-pdf-cli
python3 -I scripts/run_spike.py --engines papyr --jobs 1
python3 -I scripts/check_papyr.py           # papyr against raw hayro
```

## Licence

MIT OR Apache-2.0, at your option, except the parts ported from PDF.js,
which are Apache-2.0 only: [NOTICE](NOTICE) lists them.
