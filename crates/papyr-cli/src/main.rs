//! papyr's command line: inspect and render PDFs, and time them for the corpus.
//!
//! ```text
//! papyr info <file.pdf> [--password <pw>]
//! papyr render <file.pdf> [--pages 1,3-5|all] [--scale 2] [--out <dir>] [--password <pw>]
//! papyr bench <file.pdf> <out-dir> <max-pages>
//! ```
//!
//! `bench` prints one JSON line in the spike's format (see scripts/run_spike.py),
//! so the corpus can be run through papyr's own API.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use papyr_core::{Bitmap, Document, OpenOptions, RenderOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("info") => info(&args[1..]),
        Some("render") => render(&args[1..]),
        Some("bench") => bench(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  papyr info <file.pdf> [--password <pw>]
  papyr render <file.pdf> [--pages 1,3-5|all] [--scale 2] [--out <dir>] [--password <pw>]
  papyr bench <file.pdf> <out-dir> <max-pages>";

struct Args {
    file: PathBuf,
    flags: Vec<(String, String)>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let file = args.first().ok_or(USAGE)?.into();
    let mut flags = Vec::new();
    let mut rest = args[1..].iter();
    while let Some(flag) = rest.next() {
        let name = flag
            .strip_prefix("--")
            .ok_or_else(|| format!("unexpected {flag}\n{USAGE}"))?;
        let value = rest
            .next()
            .ok_or_else(|| format!("--{name} needs a value"))?;
        flags.push((name.to_string(), value.clone()));
    }
    Ok(Args { file, flags })
}

impl Args {
    fn get(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

fn open(path: &Path, password: Option<&str>) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let options = OpenOptions {
        password: password.map(String::from),
        ..Default::default()
    };
    Document::open(bytes, &options).map_err(|e| format!("{}: {e}", path.display()))
}

fn info(args: &[String]) -> Result<(), String> {
    let a = parse(args)?;
    let doc = open(&a.file, a.get("password"))?;
    println!("pages: {}", doc.page_count());
    for i in 0..doc.page_count() {
        let p = doc.page(i).map_err(|e| e.to_string())?;
        println!(
            "  {:>4}  {:>7.1} × {:<7.1} pt  rotated {}°",
            i + 1,
            p.width,
            p.height,
            p.rotation
        );
    }
    Ok(())
}

fn render(args: &[String]) -> Result<(), String> {
    let a = parse(args)?;
    let mut doc = open(&a.file, a.get("password"))?;
    let scale: f32 = a
        .get("scale")
        .unwrap_or("2")
        .parse()
        .map_err(|_| "--scale must be a number")?;
    let out = PathBuf::from(a.get("out").unwrap_or("."));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let pages = page_list(a.get("pages").unwrap_or("1"), doc.page_count())?;
    let options = RenderOptions {
        scale,
        ..Default::default()
    };
    for n in pages {
        let bitmap = doc
            .render(n - 1, &options)
            .map_err(|e| format!("page {n}: {e}"))?;
        let path = out.join(format!("page-{n}.png"));
        write_png(&path, &bitmap)?;
        println!("{}  {}×{}", path.display(), bitmap.width, bitmap.height);
    }
    Ok(())
}

/// Parses `1,3-5` or `all` into 1-based page numbers.
fn page_list(spec: &str, count: usize) -> Result<Vec<usize>, String> {
    if spec == "all" {
        return Ok((1..=count).collect());
    }
    let mut pages = Vec::new();
    for part in spec.split(',') {
        let bad = || format!("bad --pages part: {part}");
        let (from, to): (usize, usize) = match part.split_once('-') {
            Some((a, b)) => (a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?),
            None => {
                let n = part.parse().map_err(|_| bad())?;
                (n, n)
            }
        };
        if from == 0 || to < from || to > count {
            return Err(format!("pages {part} are outside 1-{count}"));
        }
        pages.extend(from..=to);
    }
    Ok(pages)
}

fn bench(args: &[String]) -> Result<(), String> {
    let [file, out, max] = args else {
        return Err(USAGE.into());
    };
    let max: usize = max.parse().map_err(|_| "max-pages must be a number")?;
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;

    let t = Instant::now();
    let mut doc = match Document::open(bytes, &OpenOptions::default()) {
        Ok(doc) => doc,
        Err(e) => {
            println!(r#"{{"ok":false,"error":{:?}}}"#, format!("open: {e}"));
            return Ok(());
        }
    };
    let open_ms = t.elapsed().as_secs_f64() * 1e3;

    let options = RenderOptions {
        scale: 2.0,
        ..Default::default()
    };
    let mut rendered = Vec::new();
    for i in 0..doc.page_count().min(max) {
        let t = Instant::now();
        let result = doc.render(i, &options);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        rendered.push(match result {
            Ok(bitmap) => {
                write_png(&Path::new(out).join(format!("p{}.png", i + 1)), &bitmap)?;
                format!(
                    r#"{{"page":{},"ms":{ms:.2},"w":{},"h":{}}}"#,
                    i + 1,
                    bitmap.width,
                    bitmap.height
                )
            }
            Err(e) => format!(
                r#"{{"page":{},"ms":{ms:.2},"error":{:?}}}"#,
                i + 1,
                e.to_string()
            ),
        });
    }
    println!(
        r#"{{"ok":true,"pages":{},"open_ms":{open_ms:.2},"rendered":[{}]}}"#,
        doc.page_count(),
        rendered.join(",")
    );
    Ok(())
}

fn write_png(path: &Path, bitmap: &Bitmap) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), bitmap.width, bitmap.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&bitmap.data)
        .map_err(|e| e.to_string())
}
