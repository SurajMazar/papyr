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
| **1. Core crate** | `papyr-core` over hayro: open, page count, page sizes, render, typed errors, limits, cancellation; per-document render cache | Same corpus numbers as the spike through papyr's own API; 24 hours of fuzzing, no crashes | 3 wks |
| **2. Text** | `papyr-text`: a hayro device that collects glyph runs into `getTextContent`-shaped items; spacing, right-to-left text, character boxes | Text similarity ≥ 0.98 against pdf.js on the text-bearing corpus | 4 wks |
| **3. Browser package** | wasm bindings, module-worker host, TypeScript API, `papyr/compat`, text-layer helper, fonts and CMaps loaded lazily | The demo viewer runs in Chrome, Firefox and Safari; first download under 1 MB brotli | 4 wks |
| **4. Upstream gaps** | Knockout and isolated groups, transfer functions, shading extents: issues and pull requests to hayro | Each gap fixed upstream or documented in papyr | 4 wks, alongside 2–3 |
| **5. Hardening** | Nightly fuzzing, memory caps, worker recycling, browser benchmarks against pdf.js | Benchmark table in the README; no open crash bugs | 3 wks |
| **6. Release 0.1** | Publish the crates and the npm package, host the demo | Published | 1 wk |

The original plan, before the spike, had phases 1 to 4 write a parser,
interpreter and rasteriser from scratch (about 22 weeks). Building on hayro
replaces them.
