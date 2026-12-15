# Test fixtures

Made from papyr's own minimal PDF, so they carry papyr's licence.

| File | How it was made |
|---|---|
| `plain.pdf` | `cargo test -p papyr-pdf --test make_fixtures -- --ignored` |
| `aes256-user-papyr.pdf` | `qpdf --encrypt papyr owner-secret 256 -- plain.pdf aes256-user-papyr.pdf` (user password `papyr`) |
| `rc4-128-no-user-password.pdf` | `qpdf --allow-weak-crypto --encrypt "" owner-secret 128 --use-aes=n -- plain.pdf rc4-128-no-user-password.pdf` (opens without a password) |
| `type3-recursive-via-page-resources.pdf` | Written by hand: a Type 3 font with no `/Resources` whose glyph `a` draws `aa` with `/F1`, which the page's resources map back to the same font. Minimised from a fuzz timeout; hangs hayro 0.10, and renders at once with the vendored hayro's recursion guard. |
| `type3-font-chain.pdf` | Written by a short script: 40 distinct Type 3 fonts, each glyph drawing two glyphs of the next, about 2⁴⁰ glyphs. The recursion guard does not stop it, so it never finishes: the browser tests use it to exercise the time limit. |
