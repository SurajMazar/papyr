# Known slow or memory-hungry inputs

Inputs the fuzzers found that finish, but take far more time or memory than
their pages justify. The causes are in hayro; each is described in
`docs/upstream/`. In the browser package the host's time limit and the
engine's 2 GiB memory ceiling contain them: the request fails and the worker
is replaced.

| File | What it does | Native peak memory, time |
|---|---|---|
| `jpx-codestream-larger-than-dictionary.pdf` | A JPEG 2000 image whose dictionary says 32 × 32 and whose codestream says 16,777,249 × 33 | 1.94 GB, 8.6 s |
| `jbig2-page-taller-than-dictionary.pdf` | A JBIG2 image whose dictionary says 399 × 400 and whose page header says 399 × 1,703,936 | 0.81 GB, 0.4 s |
| `large-soft-mask-drawn-small.pdf` | A 2 × 2 image with a 34,862 × 4,332 soft mask, drawn about 60 pt wide | 1.50 GB, 2.1 s |
| `type3-recursion.pdf` | A Type 3 glyph that draws glyphs of its own font through the page's resources | does not finish |

Measured with `papyr-pdf render <file> --pages 1 --scale 0.5` on an M-series
Mac, 2026-12-15.
