//! The standard 14 fonts, supplied at run time.
//!
//! A PDF may use a font without embedding it. hayro then draws it with one of
//! 14 substitute fonts (Foxit's, about 280 KB together). With the
//! `embed-fonts` feature they are built in. Without it, a browser can keep
//! them out of the first download and fetch each one the first time a page
//! needs it:
//!
//! ```no_run
//! # use papyr_core::{Document, OpenOptions};
//! # fn fetch(_: &str) -> Vec<u8> { vec![] }
//! # let mut doc = Document::open(vec![], &OpenOptions::default()).unwrap();
//! for font in doc.needs(0)?.fonts {
//!     let bytes = fetch(&format!("fonts/{}.pfb", font.postscript_name()));
//!     doc.add_font(font, bytes);
//! }
//! let bitmap = doc.render(0, &Default::default())?;
//! # Ok::<(), papyr_core::Error>(())
//! ```

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use hayro::hayro_interpret::FontResolverFn;
pub use hayro::hayro_interpret::font::StandardFont;
use hayro::hayro_interpret::font::{FontData, FontQuery};

/// All 14 standard fonts.
pub const STANDARD_FONTS: [StandardFont; 14] = [
    StandardFont::Helvetica,
    StandardFont::HelveticaBold,
    StandardFont::HelveticaOblique,
    StandardFont::HelveticaBoldOblique,
    StandardFont::Courier,
    StandardFont::CourierBold,
    StandardFont::CourierOblique,
    StandardFont::CourierBoldOblique,
    StandardFont::TimesRoman,
    StandardFont::TimesBold,
    StandardFont::TimesItalic,
    StandardFont::TimesBoldItalic,
    StandardFont::Symbol,
    StandardFont::ZapfDingBats,
];

/// The standard font with this PostScript name, such as `Times-Roman`.
pub fn standard_font(postscript_name: &str) -> Option<StandardFont> {
    STANDARD_FONTS
        .into_iter()
        .find(|f| f.postscript_name() == postscript_name)
}

fn index(font: StandardFont) -> usize {
    STANDARD_FONTS
        .iter()
        .position(|f| f.postscript_name() == font.postscript_name())
        .expect("one of the 14")
}

/// Fonts a host has supplied, and the ones asked for but missing.
#[derive(Default)]
pub(crate) struct FontStore {
    fonts: Mutex<[Option<FontData>; 14]>,
    missing: Mutex<BTreeSet<usize>>,
}

impl FontStore {
    pub(crate) fn add(&self, font: StandardFont, data: Vec<u8>) {
        self.fonts.lock().unwrap()[index(font)] = Some(Arc::new(data));
    }

    /// Clears the record of missing fonts and returns what it held.
    pub(crate) fn take_missing(&self) -> Vec<StandardFont> {
        let missing = std::mem::take(&mut *self.missing.lock().unwrap());
        missing.into_iter().map(|i| STANDARD_FONTS[i]).collect()
    }

    fn resolve(&self, query: &FontQuery) -> Option<(FontData, u32)> {
        let font = match query {
            FontQuery::Standard(s) => *s,
            FontQuery::Fallback(f) => f.pick_standard_font(),
        };
        let i = index(font);
        if let Some(data) = &self.fonts.lock().unwrap()[i] {
            return Some((data.clone(), 0));
        }
        #[cfg(feature = "embed-fonts")]
        {
            Some(font.get_font_data())
        }
        #[cfg(not(feature = "embed-fonts"))]
        {
            self.missing.lock().unwrap().insert(i);
            None
        }
    }

    /// A resolver for hayro that reads this store.
    pub(crate) fn resolver(self: &Arc<Self>) -> FontResolverFn {
        let store = self.clone();
        Arc::new(move |query| store.resolve(query))
    }
}
