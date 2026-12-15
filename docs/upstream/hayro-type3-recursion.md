# hayro: a recursive Type 3 glyph hangs the renderer

**Status:** found 2026-12-14 by fuzzing papyr-pdf. Fixed on a local hayro
branch (`type3-recursion-guard`, on `main` at `7bf0106`) on 2026-12-15; the
patch is [`hayro-type3-recursion.patch`](hayro-type3-recursion.patch). Not
sent upstream: waiting for the owner's go-ahead. The diagrams and charts are
in a private report artifact; the numbers below are the same.

## What happens

hayro 0.10.0 never finishes rendering
[`type3-recursive-via-page-resources.pdf`](../../crates/papyr-pdf/tests/fixtures/type3-recursive-via-page-resources.pdf),
a 700-byte, one-page file. pdf.js 6.5 renders it in 0.43 s and PDFium in
0.21 s, both through the spike harness.

The file has a Type 3 font with no `/Resources`. Its glyph `a` fills a square,
then shows `(aa)` with `/F1`. Because the font has no resources, hayro looks
`/F1` up in the page's resources, which map it to the same font. Each glyph
therefore draws two more, and `MAX_NESTED_INTERPRETATION_DEPTH` (50) bounds
only the depth, so the work is about 2⁵⁰ glyphs. The fuzzed file that found it
draws about 20 recursive glyphs per glyph.

If the font has `/Resources` that point back at itself, hayro renders the file
instantly, so the self-reference is caught on that path but not on the
page-resources fallback in `font/type3.rs` (`render_glyph`).

A profile of the hang is all `render_glyph` → `interpret` → `show_glyph_run`
→ `render_glyph`.

## How fast it grows

hayro built with the depth limit lowered, one render of page 1 at scale 1 on
an Apple M4:

| Depth limit | Hand-made file (2 per glyph) | Fuzzed file (about 19 per glyph) |
|---|---|---|
| 1 | | 2.05 ms |
| 2 | | 13.6 ms |
| 3 | | 191 ms |
| 4 | | 3.9 s |
| 5 | | 74.8 s |
| 8 | 2.86 ms | |
| 12 | 22.3 ms | |
| 16 | 268 ms | |
| 20 | 4.1 s | |
| 22 | 15.9 s | |
| 50 (real) | about 135 years, extrapolated | about 10^59 s, extrapolated |

## What would fix it

1. **pdf.js's guard.** pdf.js keeps the set of Type 3 fonts it is inside
   (`type3FontRefs`) and returns an empty error font when a lookup lands on
   one. [`hayro-type3-recursion.patch`](hayro-type3-recursion.patch) ports
   this to hayro-interpret on `main`: each Type 3 glyph carries the chain of
   Type 3 fonts it is drawn inside, by the cache key of the font's dictionary
   (which hayro-font now exposes), and draws nothing if its own font is
   already there. With it both files render page 1 in under 0.01 s through
   papyr's CLI, process start included (the first, cold run took up to
   0.59 s), and every page of the corpus,
   up to 5 per file, is pixel-identical to hayro `main` without it.
2. **A limit on total work per page.** The guard does not catch a chain of
   different fonts. A file with 22 distinct Type 3 fonts, each glyph drawing
   two glyphs of the next, still asks for 2^22 glyphs: patched hayro takes
   12.5 s, PDFium 4.7 s, and pdf.js did not finish in 120 s. With 50 fonts
   every engine would hang, so the general fix is a budget of glyph programs
   or operators per page, after which the rest of the page is skipped.

## In papyr meanwhile

papyr cannot stop hayro part-way through a page. The browser package must
render in a worker with a time budget and end the worker when it runs out
(phase 3). The regression test in `crates/papyr-pdf/tests/core.rs` is
ignored until hayro is fixed.

## Draft issue for hayro

> **Type 3 glyph that recurses through page resources hangs rendering**
>
> hayro 0.10.0 does not finish rendering the attached 700-byte PDF. It has a
> Type 3 font with no `/Resources` whose glyph `a` shows `(aa)` with `/F1`;
> the page's resources map `/F1` to the same font. Each glyph draws two more,
> and since `MAX_NESTED_INTERPRETATION_DEPTH` bounds only the depth, that is
> about 2^51 glyph programs. With the limit lowered the time doubles per level
> (15.9 s at depth 22). pdf.js and PDFium render the file in well under a
> second. Found by fuzzing.
>
> pdf.js avoids it by refusing a Type 3 font it is already inside
> (`type3FontRefs`). A ~20-line port of that to hayro-interpret renders the
> file in about 1 ms and leaves our corpus renders pixel-identical; happy to
> send it as a pull request, keyed on the font dictionary.
>
> That guard does not cover a chain of distinct Type 3 fonts (22 chained fonts
> take 12.5 s in hayro, 4.7 s in PDFium, and over 120 s in pdf.js), so a cap
> on total work per page may be worth discussing too.
