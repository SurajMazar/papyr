use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hayro::hayro_interpret::kurbo::{Affine, Rect};
use hayro::hayro_interpret::{
    Context, InterpreterCache, InterpreterSettings, RenderContent, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Rotation;
use hayro::vello_cpu::color::AlphaColor;
use hayro::vello_cpu::peniko::ImageAlphaType;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::cmaps::{self, CMapRequests};
use crate::error::{Error, Limit, Result};
use crate::fonts::{FontStore, StandardFont};
use crate::markup;
use crate::text::{Builder, Collector, TextContent};

type Cache<'a> = RenderCache<'a>;

// hayro's render cache borrows from the parsed document, so the two live
// together in one self-referential cell. Keeping the cache across renders is
// what makes later pages cheap: fonts and glyph outlines are parsed once.
self_cell::self_cell!(
    struct Engine {
        owner: Pdf,
        #[not_covariant]
        dependent: Cache,
    }
);

/// Limits that protect a viewer from hostile or accidental huge inputs.
/// Each is checked before the work or allocation it guards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Largest file `open` accepts, in bytes.
    pub max_file_bytes: u64,
    /// Largest bitmap `render` produces, in pixels (width × height).
    pub max_render_pixels: u64,
    /// Largest scale `render` accepts.
    pub max_scale: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 256 * 1024 * 1024,
            // 64 million pixels is 256 MB of RGBA: an A0 poster at about 2x.
            max_render_pixels: 64_000_000,
            max_scale: 16.0,
        }
    }
}

/// How to open a document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpenOptions {
    /// The password for an encrypted document. The empty password is always
    /// tried, so most encrypted files open without one.
    pub password: Option<String>,
    /// Limits for this document.
    pub limits: Limits,
}

/// How to render a page.
#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// Pixels per PDF point. 1.0 renders at 72 dpi; 2.0 suits a high-density screen.
    pub scale: f32,
    /// Background as RGBA. Opaque white by default, as PDF.js draws.
    pub background: [u8; 4],
    /// Checked before the render starts.
    pub cancel: Option<CancelToken>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            background: [255, 255, 255, 255],
            cancel: None,
        }
    }
}

/// A flag another part of the program sets to cancel pending renders.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// A token that is not cancelled.
    pub fn new() -> Self {
        Self::default()
    }
    /// Cancels every render that has not started yet.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    /// Whether [`CancelToken::cancel`] was called.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// One page's size and rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageInfo {
    /// Width in PDF points (1/72 inch), after rotation and the crop box.
    pub width: f32,
    /// Height in PDF points, after rotation and the crop box.
    pub height: f32,
    /// Clockwise rotation in degrees: 0, 90, 180 or 270.
    pub rotation: u16,
    /// The visible area in PDF user space, `[x0, y0, x1, y1]`, before
    /// rotation: the crop box clipped to the media box. Text coordinates
    /// are in this space; PDF.js calls it the page's `view`.
    pub view_box: [f32; 4],
}

/// A rendered page: RGBA8, not premultiplied, rows top to bottom with no
/// padding, the layout `ImageData` expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub data: Vec<u8>,
}

/// What a page needs that the file does not hold: see [`Document::needs`].
#[derive(Debug, Clone, Default)]
pub struct Needs {
    /// Standard fonts to supply with [`Document::add_font`].
    pub fonts: Vec<StandardFont>,
    /// Predefined CMaps to supply with [`Document::add_cmap`], by name.
    pub cmaps: Vec<&'static str>,
}

impl Needs {
    /// Whether nothing is missing.
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty() && self.cmaps.is_empty()
    }
}

/// An open PDF document.
pub struct Document {
    // `None` only while being rebuilt after a panic.
    engine: Option<Engine>,
    settings: InterpreterSettings,
    fonts: Arc<FontStore>,
    cmaps: Arc<CMapRequests>,
    limits: Limits,
    page_count: usize,
}

impl Document {
    /// Parses `data`. Broken cross-reference data is recovered by scanning the
    /// file, so many damaged files still open.
    pub fn open(data: Vec<u8>, options: &OpenOptions) -> Result<Self> {
        let limits = options.limits;
        let len = data.len() as u64;
        if len > limits.max_file_bytes {
            return Err(Error::LimitExceeded {
                what: Limit::FileBytes,
                limit: limits.max_file_bytes,
                actual: len,
            });
        }
        let password = options.password.clone().unwrap_or_default();
        let parsed = catch_unwind(move || Pdf::new_with_password(data, &password))
            .map_err(|p| Error::Internal(panic_message(&p)))?;
        let pdf = parsed.map_err(|e| load_error(e, options.password.is_some()))?;
        let page_count = pdf.pages().len();
        let fonts = Arc::new(FontStore::default());
        let cmaps = Arc::new(CMapRequests::default());
        let settings = InterpreterSettings {
            font_resolver: fonts.resolver(),
            cmap_resolver: cmaps.resolver(),
            ..Default::default()
        };
        Ok(Self {
            engine: Some(Engine::new(pdf, |_| RenderCache::new())),
            settings,
            fonts,
            cmaps,
            limits,
            page_count,
        })
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// Size and rotation of the page at `index` (0-based).
    pub fn page(&self, index: usize) -> Result<PageInfo> {
        self.check_index(index)?;
        let pdf = self.engine().borrow_owner();
        let page = &pdf.pages()[index];
        let (width, height) = page.render_dimensions();
        let rotation = match page.rotation() {
            Rotation::None => 0,
            Rotation::Horizontal => 90,
            Rotation::Flipped => 180,
            Rotation::FlippedHorizontal => 270,
        };
        let v = page.intersected_crop_box();
        Ok(PageInfo {
            width,
            height,
            rotation,
            view_box: [v.x0 as f32, v.y0 as f32, v.x1 as f32, v.y1 as f32],
        })
    }

    /// Renders the page at `index` (0-based).
    ///
    /// The bitmap is `width * scale` by `height * scale` pixels, rounded down.
    /// If the engine panics, this returns [`Error::Internal`] and the document
    /// stays usable for other pages.
    pub fn render(&mut self, index: usize, options: &RenderOptions) -> Result<Bitmap> {
        self.check_index(index)?;
        let scale = options.scale;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(Error::InvalidScale(scale));
        }
        if scale > self.limits.max_scale {
            return Err(Error::LimitExceeded {
                what: Limit::Scale,
                limit: self.limits.max_scale as u64,
                actual: scale.ceil() as u64,
            });
        }
        let info = self.page(index)?;
        let pixels = (info.width * scale).ceil() as u64 * (info.height * scale).ceil() as u64;
        if pixels > self.limits.max_render_pixels {
            return Err(Error::LimitExceeded {
                what: Limit::RenderPixels,
                limit: self.limits.max_render_pixels,
                actual: pixels,
            });
        }
        if options
            .cancel
            .as_ref()
            .is_some_and(CancelToken::is_cancelled)
        {
            return Err(Error::Cancelled);
        }

        let [r, g, b, a] = options.background;
        let pixmap_settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: AlphaColor::from_rgba8(r, g, b, a),
        };
        let settings = &self.settings;
        let engine = self.engine.as_mut().expect("engine present");
        let result = engine.with_dependent_mut(|pdf, cache| {
            catch_unwind(AssertUnwindSafe(|| {
                let page = &pdf.pages()[index];
                let pixmap = hayro::render(
                    page,
                    cache,
                    settings,
                    &RenderSettings::default(),
                    &pixmap_settings,
                );
                let transform = Affine::scale(f64::from(scale))
                    * Affine::new(page.initial_transform(true).as_coeffs());
                (pixmap, markup::collect(page), transform)
            }))
        });
        match result {
            Ok((pixmap, markups, transform)) => {
                let (width, height) = (pixmap.width() as u32, pixmap.height() as u32);
                // Hands over the pixmap's own buffer; unpremultiplies with SIMD,
                // and only when some pixel is not opaque.
                let mut data = pixmap.take_rgba8(ImageAlphaType::Alpha);
                markup::paint(&markups, transform, &mut data, width, height);
                Ok(Bitmap {
                    width,
                    height,
                    data,
                })
            }
            Err(payload) => {
                // The cache may hold half-built entries now: start a fresh one.
                self.reset_cache();
                Err(Error::Internal(panic_message(&payload)))
            }
        }
    }

    /// Extracts the text of the page at `index` (0-based), grouped into
    /// items as PDF.js's `getTextContent` groups them.
    ///
    /// Annotations are left out, as PDF.js leaves them out. Text in a font
    /// that is neither embedded nor available is lost, so without the
    /// `embed-fonts` feature, call [`Document::needs`] first. If the
    /// engine panics, this returns [`Error::Internal`] and the document stays
    /// usable.
    pub fn text(&self, index: usize) -> Result<TextContent> {
        let view = self.page_view(index)?;
        let collector = self.collect(index, RenderContent::PAGE)?;
        Ok(Builder::new(view).build(collector))
    }

    /// The fonts and CMaps the page at `index` uses that are neither in the
    /// file, built in, nor supplied yet. Supply each with
    /// [`Document::add_font`] and [`Document::add_cmap`] before rendering or
    /// extracting text, or the text in them is lost or drawn wrong. Empty
    /// when the `embed` features build everything in.
    ///
    /// This interprets the page without drawing it: about as costly as
    /// [`Document::text`], far less than [`Document::render`]. A CMap can
    /// name another one to build on, so after supplying CMaps, ask again.
    pub fn needs(&self, index: usize) -> Result<Needs> {
        self.fonts.take_missing();
        self.cmaps.take_missing();
        self.collect(index, RenderContent::all())?;
        Ok(Needs {
            fonts: self.fonts.take_missing(),
            cmaps: self.cmaps.take_missing(),
        })
    }

    /// Supplies one of the standard fonts, as the bytes of a Type 1 (`.pfb`)
    /// or OpenType font. Pages rendered afterwards use it; the render cache is
    /// reset, so nothing drawn while it was missing is reused.
    pub fn add_font(&mut self, font: StandardFont, data: Vec<u8>) {
        self.fonts.add(font, data);
        self.reset_cache();
    }

    /// Supplies one of the [`PREDEFINED_CMAPS`](crate::PREDEFINED_CMAPS) as a
    /// text CMap. Returns false, and keeps nothing, for any other name. A
    /// supplied CMap is shared by every document in the process and kept
    /// for its lifetime.
    pub fn add_cmap(&mut self, name: &str, data: Vec<u8>) -> bool {
        let added = cmaps::add(name, data);
        if added {
            self.reset_cache();
        }
        added
    }

    /// Interprets the page into a [`Collector`], which keeps glyphs and draws
    /// nothing.
    fn collect(&self, index: usize, content: RenderContent) -> Result<Collector> {
        let view = self.page_view(index)?;
        let pdf = self.engine().borrow_owner();
        let settings = InterpreterSettings {
            render_content: content,
            ..self.settings.clone()
        };
        catch_unwind(AssertUnwindSafe(|| {
            let page = &pdf.pages()[index];
            let cache = InterpreterCache::new();
            let mut context = Context::new(Affine::IDENTITY, view, &cache, pdf.xref(), settings);
            let mut collector = Collector::default();
            interpret_page(page, &mut context, &mut collector);
            collector
        }))
        .map_err(|p| Error::Internal(panic_message(&p)))
    }

    fn page_view(&self, index: usize) -> Result<Rect> {
        self.check_index(index)?;
        let v = self.engine().borrow_owner().pages()[index].intersected_crop_box();
        Ok(Rect::new(v.x0, v.y0, v.x1, v.y1))
    }

    fn reset_cache(&mut self) {
        let pdf = self.engine.take().expect("engine present").into_owner();
        self.engine = Some(Engine::new(pdf, |_| RenderCache::new()));
    }

    fn check_index(&self, index: usize) -> Result<()> {
        if index < self.page_count {
            Ok(())
        } else {
            Err(Error::PageOutOfRange {
                index,
                count: self.page_count,
            })
        }
    }

    fn engine(&self) -> &Engine {
        self.engine.as_ref().expect("engine present")
    }
}

fn load_error(e: hayro::hayro_syntax::LoadPdfError, had_password: bool) -> Error {
    use hayro::hayro_syntax::LoadPdfError::{Decryption, Invalid};
    match e {
        Invalid => Error::Invalid,
        // hayro-syntax does not export `DecryptionError`, so its variants
        // cannot be named here; match on their `Debug` names instead.
        Decryption(d) => match format!("{d:?}").as_str() {
            "PasswordProtected" if had_password => Error::WrongPassword,
            "PasswordProtected" => Error::PasswordRequired,
            "UnsupportedAlgorithm" => Error::UnsupportedEncryption,
            _ => Error::InvalidEncryption,
        },
    }
}

fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "engine panicked".into())
}
