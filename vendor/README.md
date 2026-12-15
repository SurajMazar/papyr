# Vendored hayro

A copy of [hayro](https://github.com/LaurenzV/hayro) with changes not yet
upstream. The workspace's `[patch.crates-io]` in `Cargo.toml` (and
`fuzz/Cargo.toml`) points every hayro crate here, so builds from this
repository use it: the npm package's WebAssembly, the CLI from source, the
tests and the fuzzers. The crates published to crates.io do not: a `[patch]`
does not travel with a published crate, so `papyr-pdf` from crates.io uses
hayro 0.10 from crates.io, without these changes.

## What it is

hayro `main` at `7bf0106`, plus seven commits on a local branch:

| Change | Draft for upstream |
|---|---|
| Decode JPEG images at the size they are drawn | [hayro-memory.md](../docs/upstream/hayro-memory.md) |
| Decode Flate images at the size they are drawn | same |
| Convert image colours in place, in pieces | same |
| Bound soft-mask memory | same |
| Store shading textures as RGBA8 | same |
| Support the BrotliDecode filter | [hayro-brotli-decode.md](../docs/upstream/hayro-brotli-decode.md) |
| Skip a Type 3 glyph whose font is already being drawn | [hayro-type3-recursion.md](../docs/upstream/hayro-type3-recursion.md) |

None of them has been posted to hayro yet.

Each folder is the crate as `cargo package` produced it (so its manifest
stands alone), with `Cargo.toml.orig`, `.cargo_vcs_info.json` and the
per-crate `Cargo.lock` removed. The crates keep their licence, MIT OR
Apache-2.0, and their `LICENSE-MIT` and `LICENSE-APACHE` files.

## Updating it

From a hayro checkout with the changes on a branch:

```bash
cargo package --no-verify -p hayro -p hayro-syntax -p hayro-interpret -p hayro-font -p hayro-cmap -p hayro-postscript -p hayro-ccitt -p hayro-jbig2 -p hayro-jpeg2000
```

Unpack each `target/package/<crate>-<version>.crate` into `vendor/hayro/<crate>`.

## Dropping it

Once hayro publishes releases with these changes, delete `vendor/`, the two
`[patch.crates-io]` sections, and raise papyr's hayro requirement.
