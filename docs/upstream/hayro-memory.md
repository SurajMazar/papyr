# Draft: less memory, and some speed, when rendering images, soft masks and shadings

Not posted. Five commits on the local `papyr-perf` branch of a hayro clone,
on top of `main` (`7bf0106`) with the Brotli and Type 3 fixes; the patch is
[`hayro-memory.patch`](hayro-memory.patch). Each commit stands alone and can
be its own pull request.

hayro's peak memory on a page is mostly decoded images and soft masks, held at
full size even when the page draws them much smaller. These changes keep the
peak near what the page needs.

| Commit | What changes | Measured (native, scale 1.5, peak MB / ms) |
|---|---|---|
| Decode JPEGs at the size they are drawn | An image drawn at half its size or less goes through jpeg-decoder's reduced IDCT (1/2, 1/4, 1/8). Gray and RGB only; colour-keyed images keep the full decode. Adds `jpeg-decoder` (`default-features = false`). | `large_jpeg_downscale` 65.0 / 24 → 4.2 / 6; `22060_A1_01_Plans` 42.4 / 138 → 15.6 / 82 |
| Decode Flate images at the size they are drawn | 8-bit images drawn at half size or less are inflated a row at a time, PNG predictors applied, and box-filtered as they go. Otherwise the output buffer is sized from the image up front. | `images` 49.6 / 19–23 → 6.5 / 16–18; `perf_images_scan_gray` 17.2 → 8.8 |
| Convert image colours in place, in pieces | No second full-size buffer when a colour space can't convert in place. | part of the rows above |
| Bound soft-mask memory | A soft mask is rasterized only over its group's bounding box, and once masks held for a scene pass 4 MB, what has been drawn is rasterized and a new scene begins. | `perf_transparency_soft_masks` 59.2 / 73 → 13.6 / 42 |
| Store shading textures as RGBA8 | The shading canvas is write-only and quantised to 8 bits by every caller, so it stops storing four `f32`s. | `perf_shadings_mesh_patches` 13.4 → 8.8, same speed |

## Checks

- **Unit test**: `decode_scaled_matches_box_filter` checks the scaled Flate
  decode against a full decode averaged by hand, for 1, 3 and 4 channels,
  with and without a PNG predictor, with both inflaters (zlib-rs and miniz).
- **Corpus** (540 files, up to 5 pages each, against the same branch without
  these commits): 749 pages identical, 17 changed. Against pdf.js the count
  of matching pages is unchanged (588 of 626); one page scores worse and stays
  far inside the threshold (`two_pages` p2, 0.025 → 0.055 where 1 fails).
  - Moved toward pdf.js: `perf_images_scan_gray` mean difference 2.67 →
    1.04, the Flate page of `imagemagick-images` 8.90 → 0.20.
  - Moved away a little: `22060_A1_01_Plans` 3.41 → 4.03,
    `large_jpeg_downscale` 0.17 → 0.53 (the reduced IDCT filters differently
    from a full decode and sampling).
- **Size**: papyr's wasm grows by about 80 KB brotli, almost all of it
  jpeg-decoder.

## Before posting

hayro's AGENTS.md asks for reference images (`tests/references.lock`) to be
updated with rendering changes, for few code comments, and for no comparisons
with other viewers in pull requests. These drafts don't do that yet.
