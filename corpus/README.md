# Corpus

The PDFs are not committed: each source keeps its own licence. Run
`scripts/fetch_corpus.sh` to download them here and build `manifest.json`.

| Set | Source | Files used | Licence |
|---|---|---|---|
| `pdfjs` | [mozilla/pdf.js](https://github.com/mozilla/pdf.js) `test/pdfs`, files in the repo (not `.link` files) | 300, sampled with seed 42 | per file; the repo is Apache-2.0 |
| `pypdf` | [py-pdf/sample-files](https://github.com/py-pdf/sample-files) | all 41 | CC BY-SA 4.0 |
| `qpdf` | [qpdf/qpdf](https://github.com/qpdf/qpdf) `qpdf/qtest/qpdf` | 120, sampled with seed 42 | per file; the repo is Apache-2.0 |
| `broken` | 40 of the `pdfjs` sample, damaged by `build_corpus.py` | 79 | as their originals |

Broken copies come in two kinds: `.badxref` (the `startxref` offset replaced
with nines, so it points nowhere) and `.truncated` (the last 5% of the file
cut off). One sampled file had no `startxref`, hence 79, not 80.
