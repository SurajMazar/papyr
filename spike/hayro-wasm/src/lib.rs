//! A minimal wasm entry point over hayro, built only to measure the size of a
//! hayro-based engine compiled to WebAssembly and its speed under Node.
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use wasm_bindgen::prelude::*;

/// An open document. Parsing happens once, in `open`.
#[wasm_bindgen]
pub struct Doc {
    pdf: Pdf,
}

#[wasm_bindgen]
impl Doc {
    /// Opens a PDF, or returns an error if it cannot be read.
    pub fn open(data: Vec<u8>) -> Result<Doc, JsError> {
        Pdf::new(data)
            .map(|pdf| Doc { pdf })
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Renders one page (0-based) to RGBA at `scale`: width, height, then pixels.
    pub fn render(&self, index: usize, scale: f32) -> Vec<u8> {
        let pages = self.pdf.pages();
        let Some(page) = pages.get(index) else {
            return Vec::new();
        };
        let pix = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };
        let settings = InterpreterSettings::default();
        let pixmap = render(
            page,
            &RenderCache::new(),
            &settings,
            &RenderSettings::default(),
            &pix,
        );
        let (w, h) = (pixmap.width() as u32, pixmap.height() as u32);
        let mut out = Vec::with_capacity(8 + (w * h * 4) as usize);
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(pixmap.data_as_u8_slice());
        out
    }
}
