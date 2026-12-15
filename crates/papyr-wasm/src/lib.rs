//! WebAssembly bindings for papyr-core, for the npm package's web worker.
//!
//! The worker owns one [`PdfDocument`] per open file. Errors are JavaScript
//! `Error`s whose `name` is the papyr error kind, such as `PasswordRequired`.
//! A panic in the engine aborts the module (stable wasm32 cannot unwind), so
//! the host recovers by starting a new worker.

use papyr_core::{Direction, Document, Error, Limits, OpenOptions, RenderOptions, TextContent};
use wasm_bindgen::prelude::*;

fn js_error(e: Error) -> JsValue {
    let kind = match &e {
        Error::Invalid => "InvalidPdf",
        Error::PasswordRequired => "PasswordRequired",
        Error::WrongPassword => "WrongPassword",
        Error::InvalidEncryption => "InvalidEncryption",
        Error::UnsupportedEncryption => "UnsupportedEncryption",
        Error::LimitExceeded { .. } => "LimitExceeded",
        Error::PageOutOfRange { .. } => "PageOutOfRange",
        Error::InvalidScale(_) => "InvalidScale",
        Error::Cancelled => "Cancelled",
        Error::Internal(_) => "InternalError",
    };
    let err = js_sys::Error::new(&e.to_string());
    err.set_name(kind);
    err.into()
}

/// An open PDF.
#[wasm_bindgen]
pub struct PdfDocument {
    doc: Document,
}

/// A rendered page: RGBA, not premultiplied, as `ImageData` takes it.
#[wasm_bindgen]
pub struct RenderedPage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    data: Vec<u8>,
}

#[wasm_bindgen]
impl RenderedPage {
    /// The pixels, `width * height * 4` bytes. Can be taken once.
    #[wasm_bindgen(js_name = takeData)]
    pub fn take_data(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.data)
    }
}

#[wasm_bindgen]
impl PdfDocument {
    /// Opens `data`. `max_file_bytes`, `max_render_pixels` and `max_scale`
    /// override papyr's limits when given.
    #[wasm_bindgen(constructor)]
    pub fn new(
        data: Vec<u8>,
        password: Option<String>,
        max_file_bytes: Option<f64>,
        max_render_pixels: Option<f64>,
        max_scale: Option<f32>,
    ) -> Result<PdfDocument, JsValue> {
        let d = Limits::default();
        let limits = Limits {
            max_file_bytes: max_file_bytes.map_or(d.max_file_bytes, |v| v as u64),
            max_render_pixels: max_render_pixels.map_or(d.max_render_pixels, |v| v as u64),
            max_scale: max_scale.unwrap_or(d.max_scale),
        };
        let options = OpenOptions { password, limits };
        Document::open(data, &options)
            .map(|doc| PdfDocument { doc })
            .map_err(js_error)
    }

    /// Number of pages.
    #[wasm_bindgen(js_name = pageCount)]
    pub fn page_count(&self) -> u32 {
        self.doc.page_count() as u32
    }

    /// `[width, height, rotation, x0, y0, x1, y1]` for the page at `index`
    /// (0-based): the size in points after rotation, the clockwise rotation
    /// in degrees, and the visible area in user space.
    #[wasm_bindgen(js_name = pageInfo)]
    pub fn page_info(&self, index: u32) -> Result<Vec<f32>, JsValue> {
        let p = self.doc.page(index as usize).map_err(js_error)?;
        let [x0, y0, x1, y1] = p.view_box;
        Ok(vec![p.width, p.height, p.rotation as f32, x0, y0, x1, y1])
    }

    /// Files the page needs that the PDF does not hold, as paths relative
    /// to the package's assets: `fonts/<PostScript name>.pfb` and
    /// `cmaps/<name>.cmap`. Fetch each, hand it to [`PdfDocument::supply`],
    /// and ask again until the list is empty (a CMap can build on another).
    pub fn needs(&self, index: u32) -> Result<Vec<String>, JsValue> {
        let needs = self.doc.needs(index as usize).map_err(js_error)?;
        let fonts = needs
            .fonts
            .iter()
            .map(|f| format!("fonts/{}.pfb", f.postscript_name()));
        let cmaps = needs.cmaps.iter().map(|c| format!("cmaps/{c}.cmap"));
        Ok(fonts.chain(cmaps).collect())
    }

    /// Supplies a file [`PdfDocument::needs`] asked for, by the same path.
    pub fn supply(&mut self, path: &str, data: Vec<u8>) -> Result<(), JsValue> {
        let unknown = || {
            let err = js_sys::Error::new(&format!("not a font or CMap papyr knows: {path}"));
            err.set_name("UnknownAsset");
            JsValue::from(err)
        };
        if let Some(name) = path
            .strip_prefix("fonts/")
            .and_then(|p| p.strip_suffix(".pfb"))
        {
            let font = papyr_core::standard_font(name).ok_or_else(unknown)?;
            self.doc.add_font(font, data);
            Ok(())
        } else if let Some(name) = path
            .strip_prefix("cmaps/")
            .and_then(|p| p.strip_suffix(".cmap"))
        {
            if self.doc.add_cmap(name, data) {
                Ok(())
            } else {
                Err(unknown())
            }
        } else {
            Err(unknown())
        }
    }

    /// Renders the page at `index` (0-based) at `scale` pixels per point, on
    /// the background colour `background` (RGBA, 0-255 each).
    pub fn render(
        &mut self,
        index: u32,
        scale: f32,
        background: Vec<u8>,
    ) -> Result<RenderedPage, JsValue> {
        let mut options = RenderOptions {
            scale,
            ..Default::default()
        };
        if let [r, g, b, a] = background[..] {
            options.background = [r, g, b, a];
        }
        let bitmap = self
            .doc
            .render(index as usize, &options)
            .map_err(js_error)?;
        Ok(RenderedPage {
            width: bitmap.width,
            height: bitmap.height,
            data: bitmap.data,
        })
    }

    /// The page's text as JSON: `{"items": [...]}` with PDF.js's field names
    /// (`str`, `dir`, `width`, `height`, `transform`, `hasEOL`).
    pub fn text(&self, index: u32) -> Result<String, JsValue> {
        let content = self.doc.text(index as usize).map_err(js_error)?;
        Ok(text_json(&content))
    }
}

/// Serialises text items with PDF.js's field names.
pub fn text_json(content: &TextContent) -> String {
    let mut out = String::from(r#"{"items":["#);
    for (i, item) in content.items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let dir = match item.direction {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
            Direction::Ttb => "ttb",
        };
        let t = item.transform.map(num).join(",");
        out.push_str(&format!(
            r#"{{"str":{},"dir":"{dir}","width":{},"height":{},"transform":[{t}],"hasEOL":{}}}"#,
            json_str(&item.text),
            num(item.width),
            num(item.height),
            item.has_eol,
        ));
    }
    out.push_str("]}");
    out
}

fn num(v: f32) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0".into()
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use papyr_core::TextItem;

    #[test]
    fn text_json_uses_pdfjs_names_and_escapes() {
        let content = TextContent {
            items: vec![TextItem {
                text: "a \"q\"\n".into(),
                direction: Direction::Rtl,
                transform: [12.0, 0.0, 0.0, 12.0, 10.5, 50.0],
                width: 30.25,
                height: 12.0,
                has_eol: true,
            }],
        };
        assert_eq!(
            text_json(&content),
            r#"{"items":[{"str":"a \"q\"\n","dir":"rtl","width":30.25,"height":12,"transform":[12,0,0,12,10.5,50],"hasEOL":true}]}"#
        );
    }
}
