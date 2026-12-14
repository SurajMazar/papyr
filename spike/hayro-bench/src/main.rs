//! Renders the first pages of one PDF with hayro and prints one JSON line of
//! timings. The spike's driver runs it once per file, under a timeout.
//!
//! usage: hayro-bench <file.pdf> <out-dir> <max-pages>
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (path, out, max) = (&args[1], &args[2], args[3].parse::<usize>().unwrap());
    std::panic::set_hook(Box::new(|_| {}));
    let bytes = std::fs::read(path).expect("read");

    let t = Instant::now();
    let pdf = match catch_unwind(|| Pdf::new(bytes)) {
        Ok(Ok(pdf)) => pdf,
        Ok(Err(e)) => return fail(&format!("open: {e:?}")),
        Err(_) => return fail("open: panic"),
    };
    let pages = pdf.pages();
    let open_ms = t.elapsed().as_secs_f64() * 1e3;

    let cache = RenderCache::new();
    let interp = InterpreterSettings::default();
    let settings = RenderSettings::default();
    let pix = PixmapSettings {
        x_scale: 2.0,
        y_scale: 2.0,
        bg_color: WHITE,
    };
    let mut rendered = Vec::new();
    for (i, page) in pages.iter().take(max).enumerate() {
        let t = Instant::now();
        let r = catch_unwind(AssertUnwindSafe(|| {
            render(page, &cache, &interp, &settings, &pix)
        }));
        let ms = t.elapsed().as_secs_f64() * 1e3;
        match r {
            Ok(pixmap) => {
                let (w, h) = (pixmap.width(), pixmap.height());
                std::fs::write(format!("{out}/p{}.png", i + 1), pixmap.into_png().unwrap())
                    .unwrap();
                rendered.push(format!(
                    r#"{{"page":{},"ms":{ms:.2},"w":{w},"h":{h}}}"#,
                    i + 1
                ));
            }
            Err(_) => rendered.push(format!(
                r#"{{"page":{},"ms":{ms:.2},"error":"panic"}}"#,
                i + 1
            )),
        }
    }
    println!(
        r#"{{"ok":true,"pages":{},"open_ms":{open_ms:.2},"rendered":[{}]}}"#,
        pages.len(),
        rendered.join(",")
    );
}

fn fail(msg: &str) {
    println!(r#"{{"ok":false,"error":{:?}}}"#, msg);
}
