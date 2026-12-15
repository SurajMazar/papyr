# Releasing papyr

Everything here is public and permanent: a version published to crates.io or
npm cannot be replaced, only yanked or deprecated.

## Once

1. Make the repository public, and set Pages to deploy from GitHub Actions
   (Settings → Pages → Source).
2. Sign in on the machine that publishes: `cargo login` with a crates.io
   token, `npm login` (npm asks for a one-time code if two-factor
   authentication is on).

## Each release

1. Set the version in `crates/papyr-pdf/Cargo.toml`,
   `crates/papyr-pdf-cli/Cargo.toml` (and its `papyr-pdf` dependency) and
   `packages/papyr/package.json`, and date the entry in `CHANGELOG.md`.
2. Check: `cargo publish --dry-run -p papyr-pdf -p papyr-pdf-cli` (it
   builds them against hayro from crates.io, not `vendor/`), and in
   `packages/papyr`, after `scripts/build_wasm.sh` and `npm run build`,
   `npm pack --dry-run`. CI must be green on `main`.
3. Publish the crates: `cargo publish -p papyr-pdf -p papyr-pdf-cli`.
4. Publish the npm package from `packages/papyr`: `npm publish`. Its `dist/`
   must be a fresh build of the same commit.
5. Tag and release: `git tag v0.1.0 && git push origin v0.1.0`, then
   `gh release create v0.1.0 --notes-file <the CHANGELOG entry>`. The release
   runs the Demo workflow, which deploys the demo viewer to Pages.
