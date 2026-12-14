# Fuzzing

Two targets, both of which must never panic on any input:

| Target | What it does |
|---|---|
| `open` | `Document::open`, then every page's size |
| `render` | `Document::open`, then renders the first two pages at half scale |
| `text` | `Document::open`, then extracts the text of the first two pages |

papyr-core catches engine panics so an app keeps running, but libFuzzer's panic
hook aborts first, so a panic anywhere in hayro still shows up here as a crash.
Report those upstream with the minimised input.

```bash
cargo install cargo-fuzz
scripts/fuzz_seed.sh            # seeds fuzz/corpus/<target> from corpus/ (files under 64 KB)
cargo +nightly fuzz run open -- -max_total_time=600 -timeout=10 -rss_limit_mb=2048
cargo +nightly fuzz run render -- -max_total_time=600 -timeout=10 -rss_limit_mb=2048
```

Crashes land in `fuzz/artifacts/<target>/`. Turn each into a regression test in
`crates/papyr-core/tests/` once it is fixed.
