//! Opens arbitrary bytes and renders the first two pages small. Must never
//! panic. The pixel limit keeps each run fast enough to fuzz.
#![no_main]
use libfuzzer_sys::fuzz_target;
use papyr_core::{Document, Limits, OpenOptions, RenderOptions};

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        max_render_pixels: 1_000_000,
        ..Default::default()
    };
    let options = OpenOptions {
        limits,
        ..Default::default()
    };
    if let Ok(mut doc) = Document::open(data.to_vec(), &options) {
        let render = RenderOptions {
            scale: 0.5,
            ..Default::default()
        };
        for i in 0..doc.page_count().min(2) {
            let _ = doc.render(i, &render);
        }
    }
});
