# Draft issue: image decoders size their output from the stream, not the dictionary

**Not opened.** Waiting for the owner's go-ahead. Searched hayro's issues on
2026-12-15: #1701 and #1824 fixed related JBIG2 cases; #1354 removed a fixed
JPEG 2000 dimension limit because valid wide images hit it. Nothing open
covers this.

---

**Title:** hayro-syntax: JPX and JBIG2 images are decoded at the size their
codestream claims, even when the image dictionary says it is far smaller

Found by fuzzing papyr, a wrapper over hayro 0.10.0; still reproduces on
`main` (`7bf0106`). Both files are attached.

**JPEG 2000.** An image XObject with `/Width 32 /Height 32 /Filter
/JPXDecode`, whose codestream's SIZ marker declares 16,777,249 × 33 samples
in 3 components. `hayro-syntax`'s `filter/jpx.rs` decodes the codestream at
its own size, so rendering one 220 × 220 pt page at scale 0.5 peaks at
1.94 GB and takes 8.6 s. The 1,075-byte stream is the whole cost.

**JBIG2.** An image XObject with `/Width 399 /Height 400 /Filter
/JBIG2Decode`, whose page information segment declares 399 × 1,703,936. The
page decode stays under hayro-jbig2's 1 GiB default `memory_limit` and peaks
at 0.81 GB.

In both cases the image dictionary's `/Width` and `/Height` describe the
image the page draws (ISO 32000-2, 8.9.5, Table 87, where both are required
for image XObjects). A fix that keeps #1354's wide images working: compare
the decoded size with the dictionary's before allocating, and reject the
image, or clip the decode to the dictionary's size, when the codestream is
larger. For JBIG2, the dictionary's size could also bound `memory_limit`.

**A related case, less clear-cut.** A 2 × 2 image whose `/SMask` is
34,862 × 4,332 at 1 bit per sample (38 KB of Flate data), drawn about 60 pt
wide. hayro decodes the mask at full size and peaks at 1.5 GB, about 10
bytes per mask sample. The file does declare that mask, so this is a
question of decoding big masks at the size they are drawn, and may be a
separate issue.
