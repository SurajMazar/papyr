#!/usr/bin/env bash
# Builds the worker's WebAssembly module into packages/papyr/wasm/ and prints
# its size raw and after brotli.
# Needs: the wasm32-unknown-unknown target, wasm-bindgen-cli 0.2.130 (the same
# version as the crate), binaryen's wasm-opt and brotli.
# usage: scripts/build_wasm.sh [extra cargo args, such as --features embed-fonts]
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/packages/papyr/wasm"
cd "$root"
# RUSTFLAGS, when set (CI sets it), replaces .cargo/config.toml's flags, so
# add SIMD here too.
if [[ -n "${RUSTFLAGS:-}" ]]; then export RUSTFLAGS="$RUSTFLAGS -C target-feature=+simd128"; fi
cargo build -q -p papyr-wasm --target wasm32-unknown-unknown --profile wasm "$@"
rm -rf "$out" && mkdir -p "$out"
wasm-bindgen --target web --out-dir "$out" \
  target/wasm32-unknown-unknown/wasm/papyr_wasm.wasm
wasm-opt -Oz --enable-simd --enable-bulk-memory --enable-nontrapping-float-to-int \
  --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue \
  "$out/papyr_wasm_bg.wasm" -o "$out/papyr_wasm_bg.wasm"
raw=$(wc -c < "$out/papyr_wasm_bg.wasm")
br=$(brotli -c -q 11 "$out/papyr_wasm_bg.wasm" | wc -c)
glue=$(brotli -c -q 11 "$out/papyr_wasm.js" | wc -c)
printf 'papyr_wasm_bg.wasm: %d bytes, %d brotli; glue %d brotli\n' "$raw" "$br" "$glue"
