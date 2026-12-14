# Plan

papyr is a PDF parsing and rendering engine in Rust, compiled to WebAssembly
and run in a web worker, meant as a drop-in alternative to PDF.js for the
parts of PDF.js most apps use. Estimates assume one person part-time, about
15 hours a week.

| Phase | What | Done when | Est. |
|---|---|---|---|
| **0. Spike** | Corpus, a pdf.js reference harness, and existing engines measured against it | ADR-0001 picks build or adopt, with numbers | 3 wks |
| **1. Core parser** | Lexer, parser, xref (tables, streams, hybrid, `/Prev`), object streams, recovery, filters, encryption, page tree, limits | 99% of the corpus opens with the right page count; 24 hours of fuzzing, no crashes | 5 wks |
| **2. Shapes and text** | Content interpreter, graphics state, paths, clipping, rasteriser, Type1, CFF and TrueType fonts, standard 14 substitutes | Text and vector pages match pdf.js on 80% of the corpus | 7 wks |
| **3. Images and colour** | DCT, JPX, JBIG2, CCITT, masks, colour spaces, functions, shadings, patterns | Scanned and image-heavy pages match on 85% | 5 wks |
| **4. Transparency and the rest** | Groups, soft masks, blend modes, Type3 and Type0 fonts with bundled CMaps, annotation appearances, optional content | 90% of the full corpus matches; the CJK set passes | 5 wks |
| **5. Text extraction** | `getTextContent`-compatible output, spacing, right-to-left text, character boxes | Text similarity ≥ 0.98 against pdf.js | 3 wks |
| **6. JS package** | wasm bindings, worker host, TypeScript API, `papyr/compat`, text-layer helper, demo viewer | The demo runs in Chrome, Firefox and Safari | 3 wks |
| **7. Hardening** | Nightly fuzzing, memory caps, worker recycling, size work, benchmarks, docs | Size budget met; benchmark table in the README | 3 wks |
| **8. Release 0.1** | Publish the crates and the npm package | Published, demo hosted | 1 wk |

Phases 1 to 4 assume papyr writes its own engine. ADR-0001 decides whether it
does; if papyr builds on an existing engine instead, those phases become
wrapping, filling gaps and contributing upstream.
