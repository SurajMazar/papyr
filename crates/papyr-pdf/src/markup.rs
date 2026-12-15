//! Text markup annotations (highlight, underline, strike-out) that have no
//! appearance stream.
//!
//! hayro draws an annotation only from its appearance stream. For these three
//! kinds the appearance is optional, and pdf.js draws them without one, so
//! papyr paints them over the rendered page with the same geometry as pdf.js's
//! generated appearances: a highlight fills each quadrilateral with the
//! multiply blend mode, an underline is a 1-point line 1.3 points above the
//! bottom edge, and a strike-out is a 1-point line through the middle.

use hayro::hayro_interpret::kurbo::{Affine, Point, Vec2};
use hayro::hayro_syntax::object::{Array, Dict, Name, Object};
use hayro::hayro_syntax::page::Page;

const HIDDEN: u32 = 1 << 1;
const NO_VIEW: u32 = 1 << 5;
/// Samples per pixel side for anti-aliasing.
const SUB: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Highlight,
    Underline,
    StrikeOut,
}

/// A markup annotation to paint, in page space.
#[derive(Debug)]
pub(crate) struct Markup {
    kind: Kind,
    color: [f32; 3],
    opacity: f32,
    /// Each quadrilateral as (upper left, upper right, lower left, lower right).
    quads: Vec<[Point; 4]>,
}

/// The page's markup annotations that hayro will not draw.
pub(crate) fn collect(page: &Page<'_>) -> Vec<Markup> {
    let Some(annots) = page.raw().get::<Array<'_>>(b"Annots") else {
        return Vec::new();
    };
    annots
        .iter::<Dict<'_>>()
        .filter_map(|a| markup(&a))
        .collect()
}

fn markup(annot: &Dict<'_>) -> Option<Markup> {
    let kind = match annot.get::<Name<'_>>(b"Subtype")?.as_ref() {
        b"Highlight" => Kind::Highlight,
        b"Underline" => Kind::Underline,
        b"StrikeOut" => Kind::StrikeOut,
        _ => return None,
    };
    if annot.get::<u32>(b"F").unwrap_or(0) & (HIDDEN | NO_VIEW) != 0 || has_appearance(annot) {
        return None;
    }
    let color = match annot.get::<Array<'_>>(b"C") {
        None if kind == Kind::Highlight => [1.0, 1.0, 0.0],
        None => [0.0; 3],
        Some(c) => match c.iter::<f32>().collect::<Vec<_>>()[..] {
            [g] => [g; 3],
            [r, g, b] => [r, g, b],
            [c, m, y, k] => [
                (1.0 - c) * (1.0 - k),
                (1.0 - m) * (1.0 - k),
                (1.0 - y) * (1.0 - k),
            ],
            // An empty array means transparent.
            _ => return None,
        },
    };
    let opacity = annot.get::<f32>(b"CA").unwrap_or(1.0).clamp(0.0, 1.0);
    let numbers: Vec<f64> = annot
        .get::<Array<'_>>(b"QuadPoints")?
        .iter::<f32>()
        .map(f64::from)
        .collect();
    let quads: Vec<[Point; 4]> = numbers
        .as_chunks::<8>()
        .0
        .iter()
        .map(|q| std::array::from_fn(|i| Point::new(q[2 * i], q[2 * i + 1])))
        .filter(|q: &[Point; 4]| q.iter().all(|p| p.x.is_finite() && p.y.is_finite()))
        .collect();
    (!quads.is_empty() && opacity > 0.0).then_some(Markup {
        kind,
        color: color.map(|v| v.clamp(0.0, 1.0)),
        opacity,
        quads,
    })
}

fn has_appearance(annot: &Dict<'_>) -> bool {
    annot
        .get::<Dict<'_>>(b"AP")
        .and_then(|ap| ap.get::<Object<'_>>(b"N"))
        .is_some_and(|n| matches!(n, Object::Stream(_) | Object::Dict(_)))
}

/// Paints `markups` onto an unpremultiplied RGBA bitmap; `transform` maps page
/// space to pixels.
pub(crate) fn paint(
    markups: &[Markup],
    transform: Affine,
    data: &mut [u8],
    width: u32,
    height: u32,
) {
    for m in markups {
        for q in &m.quads {
            let shape = match m.kind {
                Kind::Highlight => hull(*q),
                Kind::Underline => {
                    let up = Vec2::new(0.0, 1.3);
                    line(q[2] + up, q[3] + up, 1.0)
                }
                Kind::StrikeOut => line(q[0].midpoint(q[2]), q[1].midpoint(q[3]), 1.0),
            };
            let shape = shape.map(|p| transform * p);
            fill(&shape, m, data, width, height);
        }
    }
}

/// The four corners in order around their centre, whatever order the file
/// gave them in.
fn hull(mut q: [Point; 4]) -> [Point; 4] {
    let c = Point::new(
        q.iter().map(|p| p.x).sum::<f64>() / 4.0,
        q.iter().map(|p| p.y).sum::<f64>() / 4.0,
    );
    q.sort_by(|a, b| {
        (a.y - c.y)
            .atan2(a.x - c.x)
            .total_cmp(&(b.y - c.y).atan2(b.x - c.x))
    });
    q
}

/// A line from `a` to `b`, `width` thick, as a quadrilateral.
fn line(a: Point, b: Point, width: f64) -> [Point; 4] {
    let d = b - a;
    let len = d.hypot();
    if len == 0.0 {
        return [a; 4];
    }
    let n = Vec2::new(-d.y, d.x) * (width / 2.0 / len);
    [a + n, b + n, b - n, a - n]
}

/// Fills a convex quadrilateral, anti-aliased by sampling each pixel SUB×SUB times.
fn fill(shape: &[Point; 4], m: &Markup, data: &mut [u8], width: u32, height: u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in shape {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let px0 = x0.floor().max(0.0) as usize;
    let py0 = y0.floor().max(0.0) as usize;
    let px1 = (x1.ceil().min(f64::from(width))).max(0.0) as usize;
    let py1 = (y1.ceil().min(f64::from(height))).max(0.0) as usize;
    let inside = |x: f64, y: f64| {
        let (mut pos, mut neg) = (false, false);
        for i in 0..4 {
            let (a, b) = (shape[i], shape[(i + 1) % 4]);
            let cross = (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
            pos |= cross > 0.0;
            neg |= cross < 0.0;
        }
        !(pos && neg)
    };
    let step = 1.0 / SUB as f64;
    for py in py0..py1 {
        for px in px0..px1 {
            let mut hits = 0;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let x = px as f64 + (sx as f64 + 0.5) * step;
                    let y = py as f64 + (sy as f64 + 0.5) * step;
                    hits += usize::from(inside(x, y));
                }
            }
            if hits == 0 {
                continue;
            }
            let coverage = hits as f32 / (SUB * SUB) as f32;
            let i = (py * width as usize + px) * 4;
            composite(&mut data[i..i + 4], m, m.opacity * coverage);
        }
    }
}

/// Source-over compositing with the normal or multiply blend mode, on
/// unpremultiplied pixels.
fn composite(px: &mut [u8], m: &Markup, alpha: f32) {
    let ab = f32::from(px[3]) / 255.0;
    let ar = alpha + ab * (1.0 - alpha);
    if ar <= 0.0 {
        return;
    }
    for c in 0..3 {
        let cb = f32::from(px[c]) / 255.0;
        let cs = m.color[c];
        let blended = match m.kind {
            Kind::Highlight => cb * cs,
            Kind::Underline | Kind::StrikeOut => cs,
        };
        let co = alpha * ((1.0 - ab) * cs + ab * blended) + (1.0 - alpha) * ab * cb;
        px[c] = (co / ar * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    px[3] = (ar * 255.0).round().clamp(0.0, 255.0) as u8;
}
