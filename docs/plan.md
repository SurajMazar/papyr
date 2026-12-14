# Plan

papyr is a PDF parsing and rendering engine in Rust, compiled to WebAssembly
and run in a web worker, meant as a drop-in alternative to PDF.js for the
parts of PDF.js most apps use. Estimates assume one person part-time, about
15 hours a week.

Phase 0 settled the engine: papyr builds on hayro
([ADR-0001](adr/0001-build-on-hayro.md)). The phases after it wrap hayro, add
what a browser needs, and contribute fixes upstream.

| Phase | What | Done when | Est. |
|---|---|---|---|
| **0. Spike** ✓ | Corpus, pdf.js reference harness, hayro, PDFium, lopdf and pdf-rs measured | ADR-0001 | done |
| **1. Core crate** (in progress) | `papyr-core` over hayro: open, page count, page sizes, render, typed errors, limits, cancellation; per-document render cache | Same corpus numbers as the spike through papyr's own API; 24 hours of fuzzing, no crashes | 3 wks |
| **2. Text** ✓ (target met; gaps below) | Text extraction in `papyr-core` (a `papyr-text` crate would need the document's internals): a hayro device that collects glyph runs into `getTextContent`-shaped items; spacing, right-to-left text, character boxes | Text similarity ≥ 0.98 against pdf.js on the text-bearing corpus | 4 wks |
| **3. Browser package** | wasm bindings, module-worker host, TypeScript API, `papyr/compat`, text-layer helper, fonts and CMaps loaded lazily | The demo viewer runs in Chrome, Firefox and Safari; first download under 1 MB brotli | 4 wks |
| **4. Upstream gaps** | Knockout and isolated groups, transfer functions, shading extents: issues and pull requests to hayro | Each gap fixed upstream or documented in papyr | 4 wks, alongside 2–3 |
| **5. Hardening** | Nightly fuzzing, memory caps, worker recycling, browser benchmarks against pdf.js | Benchmark table in the README; no open crash bugs | 3 wks |
| **6. Release 0.1** | Publish the crates and the npm package, host the demo | Published | 1 wk |

The original plan, before the spike, had phases 1 to 4 write a parser,
interpreter and rasteriser from scratch (about 22 weeks). Building on hayro
replaces them.

## Phase 1 status (2026-12-14)

- **Done:** `papyr-core` (open, page sizes, render, typed errors, limits,
  cancellation between renders, panic recovery, one render cache per
  document) and `papyr-cli` (`info`, `render`, `bench`); 18 tests, two of them
  on encrypted files made with qpdf; CI for formatting, clippy, tests, Rust
  1.92, a wasm build and a nightly fuzz run.
- **Corpus:** through papyr's API, the 540 files give the same results as raw
  hayro: the same 514 open, the same page counts, all 657 rendered pages
  pixel-identical, and the same speed (first page 2.1 ms median, later pages
  0.8 ms).
- **Fuzzing:** 15 minutes per target locally: 390,000 opens and 169,000
  renders with no panics, but one hang, in hayro: a Type 3 glyph that draws
  its own font through the page's resources
  ([write-up](upstream/hayro-type3-recursion.md)).
- **Left before phase 1 is done:** get the hang fixed upstream, then reach
  the 24 hours of fuzzing without a crash or hang. Untested so far: the
  panic-recovery path, because no input has made hayro panic yet.
- **For phase 3:** hayro cannot stop part-way through a page, so the worker
  host needs a time budget per render and must end the worker when it runs
  out.

## Phase 2 status (2026-12-14)

- **Done:** `Document::text(index)` returns PDF.js-shaped items (text,
  direction, transform, width, height, end of line). It ports PDF.js's
  grouping rules (`compareWithLastPosition`, its spacing factors, whitespace
  handling), its Unicode normalisation (ligatures and presentation forms, a
  table generated from Node's NFKC) and its bidi reordering (a line-for-line
  port, checked against PDF.js's own function on 5,000 generated strings).
  `papyr text` prints a page's text and `papyr text-bench` writes the corpus
  dump. 9 integration tests, a `text` fuzz target, and
  `scripts/compare_text.py` to score against PDF.js.
- **Fuzzing:** 5 minutes of the `text` target locally, about 122,000 runs:
  no crashes, hangs or out-of-memory. The Type 3 hang does not reach text
  extraction, because papyr does not run Type 3 glyph programs to get text.
- **Corpus, against PDF.js 6.5 `getTextContent`** (444 pages where PDF.js
  finds text; similarity weighted by characters):

  | | Pages | Characters | Words | Lines | Exact pages |
  |---|---|---|---|---|---|
  | Files papyr opens | 441 | **0.989** | **0.985** | 0.976 | 374 |
  | All files | 444 | 0.919 | 0.915 | 0.906 | 374 |

  The three missing pages are one file compressed with BrotliDecode, which
  hayro cannot open yet.
- **Speed:** a median 0.29 ms a page natively (p90 2.4 ms), against 31 ms
  for PDF.js under Node. Not measured in wasm yet; the spike found wasm about
  4× slower than native.
- **Hayro work found on the way:**
  - glyphs of substituted fonts carry a per-glyph stretch that is not
    exposed, so papyr undoes it when it varies within a run, taking `Tz` as
    100% (an accessor upstream would remove the guess);
  - no Unicode for fonts without a ToUnicode map, where PDF.js falls back to
    the Adobe character collections and the font's own cmap (most of the
    characters still lost, CJK files among them);
  - no device hook at form XObject boundaries, which PDF.js resets the last
    position at, so papyr ends a line there more often (most of the lines
    gap on the qpdf set);
  - BrotliDecode.
- **Not done:** vertical writing (`ttb` items), per-character boxes, and
  marked-content items (`includeMarkedContent`).
- **For phase 3:** text in a non-embedded font is lost unless the font is
  available, because hayro draws no glyphs without one. With fonts loaded
  lazily, the worker must load the standard fonts a page uses before
  extracting its text.

