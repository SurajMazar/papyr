# Gaps in hayro that papyr meets

What the phase 4 audit (2026-12-15) found. It compared hayro `main`
(`7bf0106`) with pdf.js on the 43 pages of the spike corpus where hayro did
not match, and on the pages where papyr loses text. hayro `main` renders those
43 pages exactly as 0.10.0 does.

hayro's rules ([AGENTS.md](https://github.com/LaurenzV/hayro/blob/main/AGENTS.md))
decide what goes upstream: fixes follow the PDF specification, leniency for
broken files needs real-world files that two other viewers handle, and
deliberate approximations stay.

| Gap | Pages | Where it goes |
|---|---|---|
| Non-isolated group with no effect of its own drawn as isolated (a highlight hides its text) | `issue13242` | **Fixed** on a local hayro branch: [draft PR](hayro-pass-through-groups.md). 1 page better, 625 unchanged. |
| Non-isolated groups with an effect; knockout groups | `knockout_blend_multiply`, `knockout_nested_group_alpha` | Needs layers vello_cpu lacks: [draft issue](hayro-non-isolated-knockout-groups.md) |
| JPX and JBIG2 images decoded at the size their stream claims, not the dictionary's (up to 1.9 GB for a 32 × 32 image) | fuzz inputs in `fuzz/known/` | [draft issue](hayro-image-dimension-memory.md) |
| A Type 3 glyph that recurses through the page's resources hangs | fuzz input | **Fixed** on a local hayro branch: [draft PR](hayro-type3-recursion.md). All corpus pages unchanged. A chain of distinct Type 3 fonts still needs a work budget; hayro's #1052 asks for cancellation. |
| Markup annotations without an appearance stream are not drawn | `issue12337`, `issue18768_stateful_spacing`, `annotation-polyline-polygon-without-appearance` | Optional in the specification; hayro draws only appearance streams. A papyr feature: draw highlights from `/QuadPoints` and `/C`. |
| DeviceCMYK through an ICC profile | `postscript_type4_many_outputs` | Deliberate in hayro; pdf.js uses a formula |
| Line width 0 drawn as a 1-pixel hairline | `issue20294_reduced` | Specification-correct; pdf.js draws it thicker |
| Two-byte GBK text in a simple TrueType font | `SimFang-variant` | Leniency, a pdf.js heuristic |
| ToUnicode stream compressed without a `/Filter` | `issue8061` | Leniency |
| Unicode of symbolic TrueType fonts without an encoding, and non-embedded CID fonts with Identity encoding | `issue2017r`, `issue4722` | Beyond the specification's text-extraction rules |
| BrotliDecode | `Brotli-Prototype-FileA`, `brotli-predictors` | **Fixed** on a local hayro branch: [draft PR](hayro-brotli-decode.md), for hayro's #1356. The 25-page file opens and matches pdf.js; all other pages unchanged. |
| A device hook at form XObject boundaries (text spacing) | qpdf set | hayro's #1682 asks for it |
| The per-glyph stretch of substituted fonts is not exposed | text spacing | Small public API; worth an issue once #1682 settles |
| Images and soft masks held at full size when drawn small; shading textures stored as floats | `large_jpeg_downscale`, `images`, `22060_A1_01_Plans`, `perf_transparency_soft_masks`, `perf_shadings_mesh_patches` | **Fixed** on a local hayro branch: [draft](hayro-memory.md), five commits. Peaks fall by 35–94% on those files; matching pages against pdf.js unchanged. |
