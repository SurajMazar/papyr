# hayro: a recursive Type 3 glyph hangs the renderer

**Status:** found 2026-12-14 by fuzzing papyr-core; not yet reported upstream.

## What happens

hayro 0.10.0 never finishes rendering
[`type3-recursive-via-page-resources.pdf`](../../crates/papyr-core/tests/fixtures/type3-recursive-via-page-resources.pdf),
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

## What would fix it

Either of these, ideally both:

- Treat a Type 3 glyph that selects its own font as pdf.js does: skip the
  nested text (pdf.js warns that the font references itself).
- Bound the total work, not only the depth: a budget of glyphs or operators
  per page, after which the rest of the page is skipped.

## In papyr meanwhile

papyr cannot stop hayro part-way through a page. The browser package must
render in a worker with a time budget and end the worker when it runs out
(phase 3). The regression test in `crates/papyr-core/tests/core.rs` is
ignored until hayro is fixed.

## Draft issue for hayro

> **Type 3 glyph that recurses through page resources hangs rendering**
>
> hayro 0.10.0 does not finish rendering the attached 700-byte PDF. It has a
> Type 3 font with no `/Resources` whose glyph `a` shows `(aa)` with `/F1`;
> the page's resources map `/F1` to the same font. Each glyph draws two more,
> and since `MAX_NESTED_INTERPRETATION_DEPTH` bounds only the depth, that is
> about 2^50 glyphs. pdf.js and PDFium render it in well under a second. When
> the font has its own `/Resources` pointing at itself, hayro is fine.
>
> Found by fuzzing. A fix could skip glyph procedures that select their own
> font, as pdf.js does, or cap total glyphs or operators per page. Happy to
> send a pull request if either direction suits you.
