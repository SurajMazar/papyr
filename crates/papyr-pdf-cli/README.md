# papyr-pdf-cli

A command line for [papyr-pdf](https://crates.io/crates/papyr-pdf): read a
PDF's pages, render them to PNG and extract their text.

```bash
cargo install papyr-pdf-cli
papyr-pdf info file.pdf [--password <pw>]
papyr-pdf render file.pdf --pages 1-3 --scale 2 --out pages/
papyr-pdf text file.pdf --pages 1
```

`bench` and `text-bench` time rendering and text extraction over a file's
first pages.

MIT OR Apache-2.0, at your option.
