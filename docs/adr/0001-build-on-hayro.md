# ADR-0001: Build papyr on hayro, not from scratch and not on PDFium

- Status: proposed
- Date: 2026-12-14

## Context

papyr's goal is a memory-safe PDF engine, compiled to WebAssembly and run in a
web worker, that can stand in for the parts of PDF.js most apps use. Phase 0
asked whether to write the engine ourselves, wrap PDFium compiled to wasm, or
build on an existing pure-Rust stack.

We ran each candidate on 540 public PDFs (`corpus/README.md`): 300 sampled from
pdf.js's test suite, all 41 of pypdf's sample files, 120 from qpdf's test suite,
and 79 broken copies we made (a wrong `startxref`, or the last 5% cut off).
Each engine ran each file in its own process, rendering up to three pages at
2x, with pdf.js 6.5.438 as the reference. Scripts: `scripts/`; numbers:
`results/summary.json` and `results/timings.json`.

Candidates:

- **hayro 0.10.0**: a pure-Rust parser, interpreter and CPU rasteriser
  (`hayro-syntax`, `hayro-interpret`, `hayro`), with its own JPEG 2000, JBIG2
  and CCITT decoders, built-in standard fonts and CJK CMaps. MIT OR
  Apache-2.0. `#![forbid(unsafe_code)]`.
- **PDFium**, as the `@embedpdf/pdfium` 2.15.1 wasm build: the C++ engine in
  Chrome.
- **Our own engine**: no code to measure. We measured the existing Rust
  parsers it would most likely start from, **lopdf 0.48** and **pdf-rs 0.10**,
  for how many files they open with the right page count.

### Opening files

| | pdf.js | PDFium | hayro | lopdf | pdf-rs |
|---|---|---|---|---|---|
| Opens, all 540 | 488 | 483 | **514** | 510 | 402 |
| Same page count as pdf.js, of 489 it opened | – | 480 | **484** | 482 | 401 |
| Opens, 79 broken | 42 | 42 | **70** | 69 | 3 |
| Crashes or timeouts | 3 | 1 | **0** | – | – |

pdf.js fails on 33 of the 39 truncated files with "Invalid PDF structure".

### Pixels: how often each engine matches pdf.js

A page matches when, after both renders are box-filtered 4x smaller, fewer
than 1% of pixels differ by more than 40 in any channel. 626 pages were
compared.

| Set | Pages | hayro matches | PDFium matches |
|---|---|---|---|
| pdfjs | 329 | 294 (89%) | 275 (84%) |
| pypdf | 65 | 63 (97%) | 60 (92%) |
| qpdf | 188 | 183 (97%) | 182 (97%) |
| broken (pdf.js opened them) | 44 | 43 (98%) | 40 (91%) |
| **All** | **626** | **583 (93%)** | **557 (89%)** |

PDFium against pdf.js is the baseline: two mature engines disagree on about
11% of pages under this metric, so a disagreement is not by itself a bug in
either.

Of the 33 broken files pdf.js could not open, hayro's first page matched pdf.js's
render of the intact original on 19, came close on 1, differed on 5, and
rendered nothing on 8. PDFium opened none of them.

The six worst hayro pages, looked at by eye:

- `issue12418_reduced`, a Czech text page: hayro right, pdf.js wrong (pdf.js shows garbage glyphs
  where hayro shows the Czech text).
- `brotli-predictors`: uses BrotliDecode, which is not in the PDF
  specification; neither engine is wrong.
- `knockout_blend_multiply`: a knockout group, a gap hayro documents.
- `perf_structure_transfer_functions` and `axial_shading_pattern_matrix`:
  transfer functions and a shading's extent, hayro gaps.
- `annotation_shading_ctm`: the two disagree and we could not tell which is
  right.

### Size, after `wasm-opt -Oz` and brotli

| | Brotli size |
|---|---|
| hayro, fonts and CMaps built in | 1.35 MB (1.31 MB with SIMD) |
| hayro, without built-in fonts and CMaps | 0.82 MB |
| PDFium (`@embedpdf/pdfium`) | 1.65 MB |
| pdf.js main and worker scripts | 0.42 MB, plus decoders, fonts and CMaps fetched when needed |

### Speed, Apple Silicon, one run, 477 files every engine rendered

Each file runs in a fresh process, so the first page is a cold first page.
Milliseconds.

| | Open p50 | First page p50 | First page p90 | Later pages p50 |
|---|---|---|---|---|
| pdf.js, Node | 55.2 | 69.0 | 122.1 | 2.0 |
| PDFium, wasm in Node | 2.3 | 18.1 | 48.2 | 2.0 |
| hayro, native | 0.1 | 2.0 | 10.7 | 0.8 |
| hayro, wasm + SIMD in Node | 2.8 | 30.2 | 63.3 | 7.7 |

## Decision

Build papyr on hayro. papyr owns what hayro does not do and what a browser
needs:

1. The wasm build, the worker host, the TypeScript API shaped like PDF.js,
   and `papyr-pdf/compat`.
2. Text extraction compatible with `getTextContent`, as a `hayro-interpret`
   device that collects glyph runs, and the text-layer helper.
3. Loading built-in fonts and CMaps lazily, so the first download is closer to
   0.82 MB than 1.35 MB.
4. Limits, cancellation and memory handling for untrusted files in a worker.
5. The corpus, the visual-diff harness and fuzzing, run against each hayro
   release we adopt.

Gaps in hayro (knockout and isolated groups, transfer functions, the shading
cases above) are fixed upstream where the maintainer accepts them, not in a
fork. papyr's public API never exposes hayro's types, so the engine underneath
can change.

## Consequences

- Phases 1 to 4 of the plan, writing a parser, interpreter and rasteriser,
  are replaced by wrapping hayro and contributing to it. That is most of a
  year of part-time work saved.
- papyr depends on a project one person has written almost all of (LaurenzV:
  1,999 commits; the next contributor has 31). We pin versions, keep our own
  corpus results per release, and keep the crate boundary clean enough to
  swap engines.
- The first download is about three times pdf.js's initial scripts unless the
  font and CMap assets load lazily. That work is now in scope.
- Later pages in wasm look slower than pdf.js (7.7 against 2.0 ms). The wasm
  bench creates a new render cache per page, unlike the native bench, so this
  overstates the cost. Measure again with a cache kept per document before
  drawing conclusions.

## Alternatives considered

- **PDFium in wasm.** It matched pdf.js on fewer pages here (89% against
  93%), opened none of the broken files pdf.js could not, is larger (1.65 MB),
  and is C++, so it does not meet papyr's memory-safety goal. Its strength is
  years of use in Chrome; it stays our second reference renderer.
- **Writing our own.** lopdf already opens about as many files as hayro, so a
  parser is reachable. The interpreter, fonts, image decoders and rasteriser
  are not: hayro has spent most of two years on them and still has gaps.
  Writing our own would delay a usable release by most of a year for no
  measured gain.
- **pdf-rs as a base.** It opened 402 of 540 files and 3 of the 79 broken ones.

## What this spike did not check

- Whether hayro's test suite already contains some of these pdf.js files. It
  says much of it comes from pdf.js's and PDFBox's suites, which favours hayro
  on the `pdfjs` set. The pypdf and qpdf sets, which it does not cite, are the
  fairer test, and hayro matched 97% of pages on both.
- The metric's thresholds were chosen, not calibrated against human judgement.
- pdf.js ran in Node with `@napi-rs/canvas`, not in a browser. Its open time
  includes setting up a fake worker.
- Only the first three pages of each file, on one machine, in one run.
- hayro has encryption code (`hayro-syntax/src/crypto`) but we did not test
  password handling. Nothing ran in a browser yet.
- Text extraction quality, since hayro has no `getTextContent` equivalent.
