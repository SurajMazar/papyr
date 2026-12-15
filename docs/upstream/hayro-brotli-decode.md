# hayro: support the BrotliDecode filter

**Status:** fixed on a local hayro branch (`brotli-decode`, on `main` at
`7bf0106`), 2026-12-15. Not sent upstream: waiting for the owner's go-ahead.
The patch is [`hayro-brotli-decode.patch`](hayro-brotli-decode.patch).

## The gap

hayro does not know the `BrotliDecode` filter, which the PDF Association has
now specified for PDF (hayro's issue #1356 tracks it). Of the 540 corpus
files, two use it:

- `pdfjs/Brotli-Prototype-FileA` (25 pages) compresses its cross-reference
  stream with Brotli, so hayro cannot open the file at all. pdf.js renders it.
- `pypdf/brotli-predictors` draws one image with `FlateDecode` and the same
  image with `BrotliDecode`, both with PNG predictors. hayro draws only the
  first.

## The fix

A `BrotliDecode` variant of `Filter`, decoded with `brotli-decompressor` 5
(decoder only; the workspace already depends on it through `brotli`). Like
`FlateDecode`, it applies `DecodeParms` predictors and keeps what decoded
before damage at the end of a stream. Without the `std` feature the filter
reads as unsupported. Two unit tests: a real Brotli stream, and garbage.

Adding a variant to the public `Filter` enum is a breaking change for
hayro-syntax.

## Measured

papyr built against hayro `main` with and without the patch, every corpus file,
up to 5 pages each:

- 760 pages pixel-identical.
- `Brotli-Prototype-FileA` opens; its pages match pdf.js (scores 0.24, 0.13
  and 0.10, under the threshold of 1).
- `brotli-predictors`: both images are now drawn correctly. The page still
  scores 21.6 against pdf.js, because pdf.js 6.5 draws the Brotli copy wrong:
  it skips the predictor.

## Draft pull request

> **hayro-syntax: Support the BrotliDecode filter**
>
> Closes #1356. Adds `Filter::BrotliDecode`, decoded with the decoder-only
> `brotli-decompressor` already in the workspace, with predictors applied as
> for `FlateDecode` and a truncated stream kept up to the damage. Without
> `std` it reads as unsupported.
>
> Tested on pdf.js's `Brotli-Prototype-FileA.pdf` (Brotli cross-reference
> stream; 25 pages, now opens and matches pdf.js) and pypdf's
> `brotli-predictors.pdf` (Brotli plus PNG predictors; now drawn correctly,
> where pdf.js 6.5 gets the predictor wrong). Happy to add either to the test
> manifest.
