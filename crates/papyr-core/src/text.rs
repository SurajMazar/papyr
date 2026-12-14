// Portions ported from PDF.js (https://github.com/mozilla/pdf.js),
// Copyright Mozilla Foundation, licensed under the Apache License 2.0. This
// file is distributed under the Apache License 2.0 only; see NOTICE.

//! Text extraction in the shape of PDF.js's `getTextContent`.
//!
//! hayro interprets the page into [`Collector`], a device that keeps each
//! glyph's Unicode text and geometry and ignores everything else. Glyphs are
//! then grouped into items with PDF.js's rules (`compareWithLastPosition` in
//! its evaluator), so the items, their spaces and their line ends match what
//! PDF.js returns for the same page. The thresholds are fractions of the font
//! size, measured along and across the text direction:
//!
//! | Gap after the previous glyph | Result |
//! |---|---|
//! | back more than 0.2 em | a new item; an end of line if the line also moved half a line |
//! | across more than one line height | an end of line |
//! | forward 0.102 to 0.6 em | a space inside the item |
//! | forward more than 0.6 em | a `" "` item, then a new item |
//! | across more than a quarter line | a new item (super- and subscripts) |
//!
//! A change of font or size starts a new item. Whitespace glyphs are not
//! copied: they only mark that a space was seen, so a run of them becomes one
//! space.

use crate::bidi;
use hayro::hayro_interpret::font::{Glyph, GlyphRun, PositionedGlyph};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Point, Rect, Vec2};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
};

/// The direction text in an item runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
    /// Top to bottom (vertical writing).
    Ttb,
}

/// A run of text with one font, size and direction, as PDF.js's
/// `TextItem`. Coordinates are in PDF user space: points, y up, before the
/// page's rotation or crop box is applied.
#[derive(Debug, Clone, PartialEq)]
pub struct TextItem {
    /// The text, with spaces inserted where the gaps between glyphs call
    /// for them.
    pub text: String,
    /// The direction of the text.
    pub direction: Direction,
    /// `[a, b, c, d, e, f]`: the font size and direction in `a`..`d`, and
    /// the start of the baseline in `e`, `f`. PDF.js's `transform`.
    pub transform: [f32; 6],
    /// Advance of the item along its direction, in user-space units.
    pub width: f32,
    /// Font size across the direction, in user-space units; 0 for a `" "`
    /// item that stands for a gap.
    pub height: f32,
    /// Whether a line ends after this item.
    pub has_eol: bool,
}

/// The text of one page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextContent {
    /// Items in content-stream order.
    pub items: Vec<TextItem>,
}

impl TextContent {
    /// The page's text as one string: items joined, with a newline after
    /// each item that ends a line.
    pub fn to_plain(&self) -> String {
        let mut out = String::new();
        for item in &self.items {
            out.push_str(&item.text);
            if item.has_eol {
                out.push('\n');
            }
        }
        out
    }
}

/// One glyph as hayro drew it.
struct RawGlyph {
    /// `None` when the font maps the glyph to no Unicode text.
    text: Option<String>,
    /// Glyph space (1/1000 em) to user space.
    matrix: Affine,
    /// Advance in glyph space units.
    advance: f64,
    /// Identifies the font, to start a new item when it changes.
    font: u128,
}

/// A device that records glyphs and ignores all drawing.
#[derive(Default)]
pub(crate) struct Collector {
    glyphs: Vec<RawGlyph>,
    /// The last filled run (glyph count, first glyph's matrix), to drop the
    /// stroke that repeats it.
    last_fill: Option<(usize, Affine)>,
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let glyphs = run.glyphs();
        let Some(first) = glyphs.first() else { return };
        // Fill-and-stroke text arrives twice, as a fill then a stroke of the
        // same run. Keep the fill.
        let key = (glyphs.len(), props.transform * first.transform());
        if matches!(mode, DrawMode::Stroke(_)) && self.last_fill == Some(key) {
            return;
        }
        self.last_fill = matches!(mode, DrawMode::Fill(_)).then_some(key);

        // hayro stretches each glyph of a substituted font to the width the
        // PDF gives it, as the innermost step of the glyph's transform. A
        // stretch differs from glyph to glyph, while horizontal scaling (Tz)
        // is the same across a run; when the ratio varies, undo it per glyph,
        // taking Tz as 100%.
        let ratio = |g: &PositionedGlyph<'_>| {
            let c = (props.transform * g.transform()).as_coeffs();
            Vec2::new(c[0], c[1]).hypot() / Vec2::new(c[2], c[3]).hypot()
        };
        let (lo, hi) = glyphs
            .iter()
            .map(ratio)
            .fold((f64::MAX, f64::MIN), |(lo, hi), r| (lo.min(r), hi.max(r)));
        let stretched = hi > lo * 1.001;

        for glyph in glyphs {
            let text = glyph.as_unicode().map(|u| match u {
                BfString::Char(c) => c.to_string(),
                BfString::String(s) => s,
            });
            // A Type 3 glyph's program is not run here, so a glyph that draws
            // more text adds nothing and cannot recurse.
            let (advance, font) = match &**glyph {
                Glyph::Outline(g) => (
                    g.advance_width().unwrap_or(0.0) as f64,
                    g.identifier().font_key(),
                ),
                Glyph::Type3(g) => (g.advance_width().unwrap_or(0.0) as f64, 3),
            };
            let mut matrix = props.transform * glyph.transform();
            if stretched {
                let r = ratio(glyph);
                if r.is_finite() && r > 0.0 {
                    matrix *= Affine::scale_non_uniform(1.0 / r, 1.0);
                }
            }
            // A one-byte code 32 with no Unicode (remapped to .notdef, or
            // missing from a subset) still separates words, as in PDF.js.
            let text = match text {
                None if glyph.char_code() == 32 => Some(" ".to_string()),
                t => t,
            };
            self.glyphs.push(RawGlyph {
                text,
                matrix,
                advance,
                font,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

// PDF.js's factors, in ems of the current font.
const TRACKING_SPACE: f64 = 0.102;
const NOT_A_SPACE: f64 = 0.03;
const NEGATIVE_SPACE: f64 = -0.2;
const SPACE_IN_FLOW_MAX: f64 = 0.6;
const VERTICAL_SHIFT: f64 = 0.25;

/// Where the last glyph ended and the size it was set in.
#[derive(Clone, Copy)]
struct Last {
    end: Point,
    /// Unit vector along the text.
    along: Vec2,
    /// Font size along the text, in user space.
    size_along: f64,
    /// Font size across the text, in user space.
    height: f64,
    /// The text matrix at `end`, for `" "` items.
    transform: [f64; 6],
}

struct Current {
    text: String,
    start: Point,
    end: Point,
    along: Vec2,
    height: f64,
    font: u128,
    transform: [f64; 6],
}

pub(crate) struct Builder {
    view: Rect,
    items: Vec<TextItem>,
    current: Option<Current>,
    last: Option<Last>,
    /// PDF.js's `twoLastChars`: whether the last two characters were a
    /// non-space then a space.
    last_chars: [bool; 2],
    last_chars_pos: usize,
}

impl Builder {
    /// `view` is the page's visible box in user space; glyphs outside it
    /// are dropped, as PDF.js does.
    pub(crate) fn new(view: Rect) -> Self {
        Self {
            view,
            items: Vec::new(),
            current: None,
            last: None,
            last_chars: [true, true],
            last_chars_pos: 0,
        }
    }

    pub(crate) fn build(mut self, collector: Collector) -> TextContent {
        for glyph in collector.glyphs {
            self.add(glyph);
        }
        self.flush();
        TextContent { items: self.items }
    }

    fn add(&mut self, g: RawGlyph) {
        let m = g.matrix.as_coeffs();
        // Em space (1 unit = font size) to user space.
        let em = [m[0] * 1000.0, m[1] * 1000.0, m[2] * 1000.0, m[3] * 1000.0];
        let x_axis = Vec2::new(em[0], em[1]);
        let size_along = x_axis.hypot();
        let height = Vec2::new(em[2], em[3]).hypot();
        if size_along == 0.0 || height == 0.0 {
            return;
        }
        let along = x_axis / size_along;
        let start = g.matrix * Point::ZERO;
        let end = g.matrix * Point::new(g.advance, 0.0);
        let text = g.text.unwrap_or_default();

        if !self.in_view(start, end) {
            return;
        }
        if !text.is_empty() && text.chars().all(char::is_whitespace) {
            self.save_last_char(true);
            return;
        }

        if let Some(cur) = &self.current
            && (cur.font != g.font || (cur.height - height).abs() > height * 1e-3)
        {
            self.flush();
        }
        self.compare_with_last(start);

        let transform = [em[0], em[1], em[2], em[3], start.x, start.y];
        let cur = self.current.get_or_insert_with(|| Current {
            text: String::new(),
            start,
            end: start,
            along,
            height,
            font: g.font,
            transform,
        });
        cur.end = end;
        if g.advance != 0.0 {
            self.last = Some(Last {
                end,
                along,
                size_along,
                height,
                transform: [em[0], em[1], em[2], em[3], end.x, end.y],
            });
        }
        if self.save_last_char(false) {
            self.current.as_mut().unwrap().text.push(' ');
        }
        self.current.as_mut().unwrap().text.push_str(&text);
    }

    fn in_view(&self, start: Point, end: Point) -> bool {
        let v = self.view;
        let (x0, x1) = (start.x.min(end.x), start.x.max(end.x));
        !(x1 < v.x0 || x0 > v.x1 || start.y < v.y0 || start.y > v.y1)
    }

    /// PDF.js's `compareWithLastPosition` for horizontal text.
    fn compare_with_last(&mut self, pos: Point) {
        let Some(last) = self.last else { return };
        if pos == last.end {
            return;
        }
        let d = pos - last.end;
        let advance_x = d.dot(last.along) / last.size_along;
        let advance_y = last.along.cross(d);
        let height = last.height;

        if advance_x < NEGATIVE_SPACE {
            if advance_y.abs() > 0.5 * height {
                self.end_line();
            } else {
                self.reset_last_chars();
                self.flush();
            }
            return;
        }
        if advance_y.abs() > height {
            self.end_line();
            return;
        }
        if advance_x <= NOT_A_SPACE {
            self.reset_last_chars();
        }
        if advance_x <= TRACKING_SPACE {
            if self.should_add_whitespace() {
                self.reset_last_chars();
                self.flush();
                self.push_space(advance_x.abs() * last.size_along, last.transform);
            }
        } else if advance_x <= SPACE_IN_FLOW_MAX {
            match &mut self.current {
                Some(cur) => {
                    cur.text.push(' ');
                    self.reset_last_chars();
                }
                None => {
                    self.reset_last_chars();
                    self.push_space(advance_x.abs() * last.size_along, last.transform);
                }
            }
        } else {
            self.flush();
            self.reset_last_chars();
            self.push_space(advance_x.abs() * last.size_along, last.transform);
        }
        if advance_y.abs() > height * VERTICAL_SHIFT {
            self.flush();
        }
    }

    fn end_line(&mut self) {
        self.reset_last_chars();
        if let Some(cur) = self.current.take() {
            self.push_item(cur, true);
        } else if let Some(last) = self.last {
            self.items.push(TextItem {
                text: String::new(),
                direction: Direction::Ltr,
                transform: to_f32(last.transform),
                width: 0.0,
                height: 0.0,
                has_eol: true,
            });
        }
    }

    fn flush(&mut self) {
        if let Some(cur) = self.current.take() {
            self.push_item(cur, false);
        }
    }

    fn push_item(&mut self, cur: Current, has_eol: bool) {
        let width = (cur.end - cur.start).dot(cur.along).abs();
        let (text, rtl) = bidi::bidi(&bidi::normalize(&cur.text));
        self.items.push(TextItem {
            text,
            direction: if rtl { Direction::Rtl } else { Direction::Ltr },
            transform: to_f32(cur.transform),
            width: width as f32,
            height: cur.height as f32,
            has_eol,
        });
    }

    fn push_space(&mut self, width: f64, transform: [f64; 6]) {
        self.items.push(TextItem {
            text: " ".into(),
            direction: Direction::Ltr,
            transform: to_f32(transform),
            width: width as f32,
            height: 0.0,
            has_eol: false,
        });
    }

    /// Records a character; true when a space should go before it, because
    /// the two characters before it were a non-space then a space.
    fn save_last_char(&mut self, is_space: bool) -> bool {
        let next = (self.last_chars_pos + 1) % 2;
        let add = !self.last_chars[self.last_chars_pos] && self.last_chars[next];
        self.last_chars[self.last_chars_pos] = is_space;
        self.last_chars_pos = next;
        add
    }

    fn should_add_whitespace(&self) -> bool {
        !self.last_chars[self.last_chars_pos] && self.last_chars[(self.last_chars_pos + 1) % 2]
    }

    fn reset_last_chars(&mut self) {
        self.last_chars = [true, true];
        self.last_chars_pos = 0;
    }
}

fn to_f32(t: [f64; 6]) -> [f32; 6] {
    t.map(|v| v as f32)
}
