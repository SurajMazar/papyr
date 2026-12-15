# papyr-pdf

Open, render and extract text from PDFs, safely. papyr-pdf is the Rust core
of [papyr](https://github.com/SurajMazar/papyr), a PDF engine meant as an
alternative to PDF.js. It wraps [hayro](https://github.com/LaurenzV/hayro), a
pure-Rust PDF renderer, and adds what a viewer handling untrusted files needs.

```rust
use papyr_pdf::{Document, OpenOptions, RenderOptions};

let bytes = std::fs::read("invoice.pdf")?;
let mut doc = Document::open(bytes, &OpenOptions::default())?;
for i in 0..doc.page_count() {
    let page = doc.page(i)?; // width and height in points, rotation in degrees
    let bitmap = doc.render(i, &RenderOptions { scale: 2.0, ..Default::default() })?;
    // bitmap.data is straight RGBA8, rows top to bottom.
    let text = doc.text(i)?; // items in the shape of PDF.js's getTextContent
    println!("{}", text.to_plain());
}
```

- **Typed errors**: not a PDF, password required, wrong password,
  unsupported encryption, page out of range, limit exceeded.
- **Limits checked before the work they guard**: file size, bitmap pixels
  and scale.
- **Panic recovery**: a page that makes the engine panic returns
  `Error::Internal`, and the other pages still render.
- **Cancellation** between renders, with a `CancelToken`.
- **Text extraction** with PDF.js's grouping, spacing, ligature
  normalisation and right-to-left reordering: on a 540-file public corpus it
  matches PDF.js on 98.9% of characters.
- **Markup annotations** without an appearance stream (highlight, underline,
  strike-out) drawn as PDF.js draws them.

The `embed` feature (on by default) builds the standard 14 fonts and the
predefined CJK CMaps into the binary. Without it, `Document::needs` says
which a page uses and `add_font` / `add_cmap` supply them, as the browser
package does to keep its download under 1 MB.

A `Document` is not `Send`: open and render it on one thread.

## Licence

MIT OR Apache-2.0, at your option, except the parts ported from PDF.js, which
are Apache-2.0 only: they are listed in [NOTICE](NOTICE).
