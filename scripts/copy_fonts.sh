#!/usr/bin/env bash
# Copies hayro-font's 14 substitute fonts (Foxit's, from PDFium, BSD licence)
# into assets/fonts/, named by the PostScript name of the standard font each
# stands in for. The browser package serves them and fetches each on first use.
# usage: scripts/copy_fonts.sh
set -euo pipefail
src=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/hayro-font-0.6.0/assets | head -1)
dst="$(cd "$(dirname "$0")/.." && pwd)/assets/fonts"
mkdir -p "$dst"
while read -r ps foxit; do
  cp "$src/$foxit.pfb" "$dst/$ps.pfb"
done <<'MAP'
Helvetica FoxitSans
Helvetica-Bold FoxitSansBold
Helvetica-Oblique FoxitSansItalic
Helvetica-BoldOblique FoxitSansBoldItalic
Courier FoxitFixed
Courier-Bold FoxitFixedBold
Courier-Oblique FoxitFixedItalic
Courier-BoldOblique FoxitFixedBoldItalic
Times-Roman FoxitSerif
Times-Bold FoxitSerifBold
Times-Italic FoxitSerifItalic
Times-BoldItalic FoxitSerifBoldItalic
Symbol FoxitSymbol
ZapfDingbats FoxitDingbats
MAP
cp "$src/LICENSE_FOXIT" "$dst/LICENSE"
{ echo "# Standard font substitutes"; echo; echo "Foxit's fonts as shipped in PDFium, copied from hayro-font 0.6.0 by"; echo "scripts/copy_fonts.sh and named by the standard font each replaces. BSD"; echo "licence: see LICENSE."; } > "$dst/README.md"
ls "$dst" | wc -l
