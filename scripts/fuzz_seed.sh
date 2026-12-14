#!/bin/sh
# Seeds each fuzz target's corpus with the spike corpus's small PDFs.
set -eu
cd "$(dirname "$0")/.."
for target in open render; do
  mkdir -p "fuzz/corpus/$target"
  find corpus -name '*.pdf*' -size -64k -type f -exec cp {} "fuzz/corpus/$target/" \;
  echo "$target: $(ls "fuzz/corpus/$target" | wc -l | tr -d ' ') seeds"
done
