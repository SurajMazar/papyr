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
| **3. Browser package** (done) | wasm bindings, module-worker host, TypeScript API, `papyr/compat`, text-layer helper, fonts and CMaps loaded lazily | The demo viewer runs in Chrome, Firefox and Safari; first download under 1 MB brotli | 4 wks |
| **4. Upstream gaps** (audited; one fix ready) | Knockout and isolated groups, transfer functions, shading extents: issues and pull requests to hayro | Each gap fixed upstream or documented in papyr | 4 wks, alongside 2–3 |
| **5. Hardening** (done) | Nightly fuzzing, memory caps, worker recycling, browser benchmarks against pdf.js | Benchmark table in the README; no open crash bugs | 3 wks |
| **6. Release 0.1** (ready; not published) | Publish the crates and the npm package, host the demo | Published | 1 wk |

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


## Phase 3 status (2026-12-15)

- **Done:**
  - `crates/papyr-wasm`: wasm-bindgen bindings with typed error names.
  - `packages/papyr`:
    - a module-worker host that runs one request at a time, with a time
      limit per request; on a time-out or an engine trap it replaces the
      worker and reopens the document;
    - the TypeScript API (`openDocument`, `getPage`, `getViewport`,
      `render`, `renderToCanvas`, `getTextContent`, `AbortSignal`
      cancelling);
    - `papyr/compat` for PDF.js-style code (`getDocument`, `getPage`,
      `getViewport`, `render`, `getTextContent`, PDF.js's error classes);
    - a text-layer helper ported from PDF.js;
    - a demo viewer and a benchmark page against PDF.js.
  - Fonts and CMaps load on demand: `Document::needs(page)` lists the
    standard fonts and predefined CMaps a page uses that the file does not
    hold, and the worker fetches them from `dist/fonts/*.pfb` and
    `dist/cmaps/*.cmap`. The CMaps are regenerated from hayro-cmap's
    bundle as text CMaps by `tools/gen-cmaps`, which checks every one
    round-trips.
  - The viewport port matches PDF.js's `getViewport` on all 240
    combinations of view box, rotation, scale, offset and flip tried.
- **Size:** the first download (API, worker, wasm) is 0.88 MB brotli,
  under the 1 MB budget; CI fails above it. Fonts are 20–40 KB each and
  CMaps up to 75 KB each, fetched only when a page needs them.
- **Build:** wasm SIMD is on (`.cargo/config.toml`). The rasteriser,
  geometry and image-decoding crates are built at `opt-level = 3`, the
  rest at `"z"`.
- **Browser tests** (`npx playwright test`, 12 tests): on CI, the 10 that
  need no corpus pass in Chromium, Firefox and WebKit (Linux builds),
  among them the demo viewer. Locally, all pass in the installed Chrome;
  Playwright's Firefox and WebKit downloads timed out here. Not run in
  Safari itself.
- **Speed in Chrome**, PDF.js 6.5 in the same browser, ms (one run each;
  this machine was low on memory, so treat it as a first look):

  | File | Engine | Open | First page | Later pages (median) |
  |---|---|---|---|---|
  | tracemonkey (14 pp, text) | papyr, all `"z"` | 19 | 86 | 35 |
  | | papyr, `-O3` + SIMD | 23 | 59 | 15 |
  | | PDF.js | 67 | 44 | 18 |
  | TAMReview (23 pp, text) | papyr, `-O3` + SIMD | 24 | 68 | 9 |
  | | PDF.js | 66 | 60 | 17 |
  | alphatrans (1 p, images) | papyr, `-O3` + SIMD | 22 | 51 | – |
  | | PDF.js | 65 | 25 | – |

  The committed build (`opt-level = 3` only for the rasteriser crates) has
  not been benchmarked yet: the machine slept through the run.
- **Still to do:** benchmark
  the committed build; the first page is slower than PDF.js because the
  worker compiles the wasm on open (streaming compile and caching the
  compiled module are the next things to try).

## Phase 4 status (2026-12-15)

- **Audit:** the 43 spike pages where hayro did not match pdf.js, and the
  files where papyr loses text, against hayro `main` (`7bf0106`). `main`
  renders those 43 pages exactly as 0.10.0 does. Every gap is classified
  in [upstream/README.md](upstream/README.md), with hayro's own rules
  deciding what is a bug: most remaining differences are pdf.js heuristics
  for broken files, deliberate choices in hayro, or optional behaviour.
- **Fixed, not yet sent upstream:** non-isolated groups without an effect
  of their own were drawn as isolated, so a multiply-blended highlight
  covered its text (`issue13242`). The fix skips the layer for those
  groups. On the whole corpus it changes one page, to a match, and leaves
  625 unchanged; no speed change. Draft PR:
  [upstream/hayro-pass-through-groups.md](upstream/hayro-pass-through-groups.md).
- **Drafted, not opened:** an issue for non-isolated groups with effects
  and knockout groups, which need layer support in vello_cpu.
- **papyr stays on hayro 0.10.0** from crates.io until the fix is merged
  and released; `scripts/recheck.py` measures any hayro build on the
  corpus.
- **Text:** papyr loses 1,793 of 168,097 non-space characters (1.1%)
  against pdf.js; over half are in two files where pdf.js's own output is
  junk. The rest are pdf.js heuristics (GBK in simple fonts, unfiltered
  ToUnicode streams, symbolic TrueType names), not hayro bugs.
- **For papyr itself:** drawing markup annotations (highlight, underline,
  strike-out) that have no appearance stream, from `/QuadPoints` and `/C`,
  as pdf.js does. Two corpus pages need it, and highlights matter in
  document review.

## Phase 5 status (2026-12-15)

- **Fuzzing in CI was broken.** The nightly job had never fuzzed:
  cargo-fuzz, installed as a release binary, defaulted to the musl target,
  which the address sanitizer rejects. It now names the gnu target.
- **Memory.** The engine is linked with a 2 GiB ceiling, so a page that
  needs more fails with `EngineCrashed` and its worker is replaced, instead
  of the tab running out of memory. WebAssembly memory never shrinks, so the
  host replaces a worker that has grown by 256 MiB since its document opened
  (`recycleAfterGrowthBytes`), after the request that grew it. After a
  second with no requests (`compactAfterIdleMs`), a worker holding more than
  8 MiB (`compactSlackBytes`) beyond the engine's live heap is replaced too,
  so memory drops back to the open size between bursts of rendering.
- **One engine download.** The page fetches and compiles the wasm once and
  passes the module to every worker, replacements included; `preload()`
  starts it early.
- **Markup annotations without an appearance stream** (highlight,
  underline, strike-out) are drawn as pdf.js draws them. On the corpus: 5
  pages better, none worse; `issue12337` and
  `issue18768_stateful_spacing` now match pdf.js.
- **Benchmark, Chrome, against pdf.js 6.5 in the same browser** (two runs,
  ranges):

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

  One machine (a laptop under memory pressure), two files; Firefox and
  Safari not measured.
- **First download:** 0.883 MB brotli (budget 1 MB).
- **Fuzzing:** the first working CI run (15 minutes per target) found no
  crashes. The render target found three inputs that make hayro's image
  decoders allocate from sizes inside the image stream rather than the
  image dictionary: up to 1.94 GB for a 32 × 32 JPEG 2000 image. They are
  in `fuzz/known/`, with a draft issue in
  [upstream/hayro-image-dimension-memory.md](upstream/hayro-image-dimension-memory.md).
  In the browser the 2 GiB ceiling contains them.
- **Still open:** 24 hours of clean fuzzing (phase 1's exit test), the
  hayro Type 3 hang and the image-size cases above, which the host's time
  limit and memory ceiling contain.

## Phase 6 status (2026-12-15)

- **Names.** `papyr` is taken on crates.io (a blog generator) and npm (an
  API-docs app), so every package is `papyr-pdf`: the crates `papyr-pdf`
  and `papyr-pdf-cli` (binary `papyr-pdf`), and the npm package
  `papyr-pdf`. The crates were renamed from `papyr-core` and `papyr-cli`.
- **Ready:** package metadata and licences (`papyr-pdf` is
  `(MIT OR Apache-2.0) AND Apache-2.0`, for the parts ported from PDF.js),
  READMEs, `CHANGELOG.md`, `docs/release.md`. `cargo publish --dry-run`
  packages and builds both crates (57.7 KiB and 13.5 KiB compressed);
  `npm pack --dry-run` gives 100 files, 2.7 MB.
- **Demo:** `.github/workflows/pages.yml` deploys the demo viewer to GitHub
  Pages on each release; the assembled site was checked in Chrome.
- **History checked before going public:** only the noreply address, no
  local paths, no large files.
- **Found while checking the demo:** CJK text in a font the file does not
  embed is not drawn (hayro substitutes only the standard 14 fonts). Text
  extraction is unaffected. Listed as a known limit; a fix needs a CJK
  fallback font, loaded on demand like the others.
- **Waiting on the owner:** making the repository public, enabling Pages,
  signing in to crates.io and npm, and the go-ahead to publish.
