#!/usr/bin/env bash
# Fetches the public PDF sets the spike corpus is drawn from, into corpus/
# (gitignored). Shallow and sparse, so only the PDFs come down.
set -euo pipefail
cd "$(dirname "$0")/../corpus"
[ -d pdfjs-src ] || { git clone -q --filter=blob:none --sparse --depth 1 https://github.com/mozilla/pdf.js pdfjs-src; git -C pdfjs-src sparse-checkout set test/pdfs; }
[ -d pypdf-samples ] || git clone -q --depth 1 https://github.com/py-pdf/sample-files pypdf-samples
[ -d qpdf-src ] || { git clone -q --filter=blob:none --sparse --depth 1 https://github.com/qpdf/qpdf qpdf-src; git -C qpdf-src sparse-checkout set qpdf/qtest/qpdf; }
python3 -I ../scripts/build_corpus.py
