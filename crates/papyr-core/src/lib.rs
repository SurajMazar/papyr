//! Open a PDF, read its page sizes and render its pages to RGBA bitmaps.
//!
//! papyr-core wraps [hayro](https://github.com/LaurenzV/hayro) behind papyr's
//! own types, so the engine underneath can change without changing this API
//! (see ADR-0001). It adds what a viewer handling untrusted files needs:
//! typed errors, limits checked before any large allocation, cancellation,
//! and recovery from an engine panic.
//!
//! ```
//! use papyr_core::{Document, OpenOptions, RenderOptions};
//!
//! # let bytes = papyr_core::testing::minimal_pdf(&[(612.0, 792.0)]);
//! let mut doc = Document::open(bytes, &OpenOptions::default())?;
//! let page = doc.page(0)?;
//! assert_eq!((page.width, page.height), (612.0, 792.0));
//!
//! let bitmap = doc.render(0, &RenderOptions { scale: 2.0, ..Default::default() })?;
//! assert_eq!((bitmap.width, bitmap.height), (1224, 1584));
//! # Ok::<(), papyr_core::Error>(())
//! ```
//!
//! A [`Document`] is not `Send`: open and render it on one thread, such as a
//! web worker. Cancellation takes effect between renders. hayro has no hook to
//! stop a page part-way, so stopping a render in progress means ending the
//! thread or worker that runs it.

#![deny(unsafe_code)]
#![warn(missing_docs)]

mod bidi;
mod cmaps;
mod document;
mod error;
mod fonts;
mod markup;
mod text;

pub use cmaps::PREDEFINED_CMAPS;
pub use document::{
    Bitmap, CancelToken, Document, Limits, Needs, OpenOptions, PageInfo, RenderOptions,
};
pub use error::{Error, Limit, Result};
pub use fonts::{STANDARD_FONTS, StandardFont, standard_font};
pub use text::{Direction, TextContent, TextItem};

#[doc(hidden)]
pub mod testing;
