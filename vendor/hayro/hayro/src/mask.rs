use crate::{GlobalState, Renderer, convert_blend_mode, derive_settings};
use hayro_interpret::{BlendMode, CacheKey, MaskType, SoftMask};
use kurbo::Rect;
use vello_cpu::color::palette::css::BLACK;
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::{Mask, Pixmap, RenderSettings};

impl Renderer<'_> {
    pub(super) fn apply_soft_mask(&mut self, mask: Option<&SoftMask<'_>>) {
        let settings = *self.ctx.render_settings();
        let global = self.global;
        let mask = mask.map(|m| {
            let width = self.ctx.width();
            let height = self.ctx.height();

            self.held_mask_bytes += usize::from(width) * usize::from(height);
            self.soft_mask_cache
                .entry(m.cache_key())
                .or_insert_with(|| draw_soft_mask(m, settings, width, height, global))
                .clone()
        });

        if let Some(mask) = mask {
            self.ctx.set_mask(mask);
        } else {
            self.ctx.reset_mask();
        }
    }

    pub(super) fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'_>>,
        blend_mode: BlendMode,
    ) {
        let settings = *self.ctx.render_settings();
        let global = self.global;
        self.ctx.push_layer(
            None,
            Some(convert_blend_mode(blend_mode)),
            Some(opacity),
            // TODO: Deduplicate
            mask.map(|m| {
                let width = self.ctx.width();
                let height = self.ctx.height();

                self.held_mask_bytes += usize::from(width) * usize::from(height);
                self.soft_mask_cache
                    .entry(m.cache_key())
                    .or_insert_with(|| draw_soft_mask(&m, settings, width, height, global))
                    .clone()
            }),
            None,
        );
    }

    pub(super) fn pop_transparency_group(&mut self) {
        self.ctx.pop_layer();
    }
}

fn draw_soft_mask(
    mask: &SoftMask<'_>,
    settings: RenderSettings,
    width: u16,
    height: u16,
    global: &GlobalState,
) -> Mask {
    let mut ctx = vello_cpu::RenderContext::new_with(width, height, derive_settings(&settings));
    ctx.set_aliasing_threshold(global.aliasing_threshold);
    let mut renderer = Renderer::new(&mut ctx, global);

    let bg_color = mask.background_color().to_rgba();
    let bg = AlphaColor::<Srgb>::new(bg_color.components());
    let apply_bg = bg_color.to_rgba8() != BLACK.to_rgba8().to_u8_array();

    if apply_bg {
        renderer.ctx.set_paint(bg);
        renderer
            .ctx
            .fill_rect(&Rect::new(0.0, 0.0, width as f64, height as f64));
        renderer.ctx.push_layer(None, None, None, None, None);
    }

    mask.interpret(&mut renderer);

    if apply_bg {
        renderer.ctx.pop_layer();
    }

    // Only the group's area can differ from the background.
    let area =
        mask.bounds()
            .inflate(1.0, 1.0)
            .intersect(Rect::new(0.0, 0.0, width as f64, height as f64));
    let (x0, y0) = (
        area.x0.floor().max(0.0) as u16,
        area.y0.floor().max(0.0) as u16,
    );
    let (x1, y1) = (
        (area.x1.ceil().min(width as f64) as u16).max(x0),
        (area.y1.ceil().min(height as f64) as u16).max(y0),
    );

    let luminosity = matches!(mask.mask_type(), MaskType::Luminosity);
    let value = |p: vello_cpu::color::PremulRgba8| {
        if luminosity {
            let luma = (p.r as f32 * 0.2126 + p.g as f32 * 0.7152 + p.b as f32 * 0.0722) / 255.0;
            (luma * 255.0 + 0.5) as u8
        } else {
            p.a
        }
    };
    let outside = if apply_bg && luminosity {
        value(bg.premultiply().to_rgba8())
    } else {
        0
    };

    let mut map = vec![outside; usize::from(width) * usize::from(height)];
    if x1 > x0 && y1 > y0 {
        let mut pix = Pixmap::new(x1 - x0, y1 - y0);
        renderer.ctx.flush();
        let mut resources = vello_cpu::Resources::default();
        renderer.ctx.render_with(
            &mut pix,
            &mut resources,
            vello_cpu::RasterizerSettings {
                offset: (-i32::from(x0), -i32::from(y0)),
                ..Default::default()
            },
        );
        let area_width = usize::from(x1 - x0);
        for (row, pixels) in pix.data().chunks_exact(area_width).enumerate() {
            let start = (usize::from(y0) + row) * usize::from(width) + usize::from(x0);
            for (out, p) in map[start..start + area_width].iter_mut().zip(pixels) {
                *out = value(*p);
            }
        }
    }

    if let Some(transfer_function) = mask.transfer_function() {
        transfer_function.apply_to(&mut map);
    }

    Mask::from_parts(map, width, height)
}
