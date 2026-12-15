# papyr-pdf

A PDF engine in Rust and WebAssembly that runs in a web worker: open a file,
render pages, extract text. It is meant as an alternative to PDF.js for the
parts most apps use, with a PDF.js-shaped compat layer for code that already
uses it. Part of [papyr](https://github.com/SurajMazar/papyr); try the
[demo viewer](https://surajmazar.github.io/papyr/).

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

Code written for PDF.js can switch its import:

```ts
import { getDocument } from "papyr-pdf/compat"; // was: from "pdfjs-dist"

const pdf = await getDocument({ url, password }).promise;
const page = await pdf.getPage(1);
const viewport = page.getViewport({ scale: 1.5 });
await page.render({ canvasContext: ctx, viewport }).promise;
const { items } = await page.getTextContent();
```

The compat layer covers those calls and PDF.js's password and invalid-file
errors; annotations, outlines, forms, printing and streaming loads are not
in it.

## Serving it

The package loads its worker, its `.wasm` and, when a page needs them, its
fonts and CMaps, from URLs next to its own module (`import.meta.url`). Serve
`dist/` as it is, or point `assetsUrl` and `wasmUrl` at a copy. The first
download is about 0.88 MB brotli; a page that uses a standard font without
embedding it fetches that font (20–40 KB).

## How it behaves

- **Off the main thread**: one module worker per open document.
- **A time limit per request** (`timeoutMs`, 20 s by default). A page that
  takes longer fails with `Timeout`, the worker is replaced and the document
  reopened, so other pages keep working. The same happens on an engine
  crash.
- **Bounded memory**: the engine stops at 2 GiB, and a worker that has grown
  by 256 MiB since its document opened (`recycleAfterGrowthBytes`) is
  replaced between requests.
- **Memory given back when idle**: after a second with no requests
  (`compactAfterIdleMs`, 0 turns it off), a worker holding more than 8 MiB
  (`compactSlackBytes`) it no longer uses is swapped for a fresh one.
- **One engine download** for every document and worker; `preload()` starts
  it early.
- **Cancelling** with an `AbortSignal`, or `renderTask.cancel()` in compat.
- Errors carry a `name`: `InvalidPdf`, `PasswordRequired`, `WrongPassword`,
  `UnsupportedEncryption`, `LimitExceeded`, `PageOutOfRange`, `Timeout`,
  `AbortError`, `EngineCrashed`.

## Licence

`(MIT OR Apache-2.0) AND Apache-2.0 AND BSD-3-Clause`: papyr's own code is
MIT OR Apache-2.0; the parts ported from PDF.js are Apache-2.0; the bundled
fonts and CMaps are BSD-3-Clause. [NOTICE](NOTICE) lists them.
