# Changelog

## 0.1.0 (unreleased)

The first release: `papyr-pdf` on npm, `papyr-pdf` and `papyr-pdf-cli` on
crates.io.

- **Open and render** PDFs over hayro 0.10, with typed errors, limits
  checked before allocation, panic recovery and cancellation.
- **Text extraction** in the shape of PDF.js's `getTextContent`: 98.9% of
  characters and 98.5% of words match PDF.js on the public corpus.
- **Markup annotations** without an appearance stream are drawn.
- **Browser package**: the engine in a module worker, a TypeScript API, a
  PDF.js-shaped compat layer (`papyr-pdf/compat`), a text-layer helper, fonts
  and CMaps fetched only when a page needs them. First download 0.97 MB
  brotli.
- **Robustness in the browser**: a time limit per request, a 2 GiB memory
  ceiling, and a worker replaced after a time-out, a crash or too much
  memory growth, with the document reopened.
- **`engineMemoryBytes`** on a document: the WebAssembly memory the engine
  holds; **`engineHeapBytes`**: the part of it in use.
- **Vendored hayro** (`vendor/`, used by the npm package and builds from
  this repository): images decoded at the size they are drawn, soft-mask
  memory bounded, shading textures stored as RGBA8, BrotliDecode files open,
  and a Type 3 glyph that draws its own font no longer hangs. Peak memory on
  image, soft-mask and shading pages falls by 35–94%; in Chrome, papyr
  renders 20 of 21 shared test files faster than PDF.js. The crates on
  crates.io use hayro 0.10 from crates.io.
- **Idle compaction**: a worker holding memory it no longer uses is
  replaced after a second without requests (`compactAfterIdleMs`,
  `compactSlackBytes`).
- **Speed**: in Chrome, opens files about 7× faster than PDF.js 6.5, draws
  the first page about 2–3× faster, and renders all pages about 1.6–1.8×
  faster, on two test files.

Known limits:

- **CJK text in a font the file does not embed is not drawn.** hayro
  substitutes only the standard 14 fonts; PDF.js falls back to the system's
  fonts. The text is still extracted.
- **Files compressed with Brotli do not open**, and a Type 3 font that
  recurses through the page's resources hangs until the time limit. Both are
  fixed on hayro branches that are not yet upstream
  ([docs/upstream](docs/upstream/README.md)).
- hayro's other open issues in [docs/upstream](docs/upstream/README.md),
  including image decoders that size their output from the image stream. The
  browser host's time limit and memory ceiling contain them.
