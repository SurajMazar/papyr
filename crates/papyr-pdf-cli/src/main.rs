//! papyr's command line: inspect and render PDFs, and time them for the corpus.
//!
//! ```text
//! papyr-pdf info <file.pdf> [--password <pw>]
//! papyr-pdf render <file.pdf> [--pages 1,3-5|all] [--scale 2] [--out <dir>] [--password <pw>]
//! papyr-pdf text <file.pdf> [--pages 1,3-5|all] [--password <pw>]
//! papyr-pdf bench <file.pdf> <out-dir> <max-pages>
//! papyr-pdf text-bench <file.pdf> <out-dir> <max-pages>
//! ```
//!
//! `bench` and `text-bench` print one JSON line in the spike's format (see
//! scripts/run_spike.py), so the corpus can be run through papyr's own API.
//! `text-bench` also writes `<out-dir>/text.json` in the shape of
//! spike/ref-js/pdfjs-text.mjs.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use papyr_pdf::{Bitmap, Direction, Document, OpenOptions, RenderOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("info") => info(&args[1..]),
        Some("render") => render(&args[1..]),
        Some("text") => text(&args[1..]),
        Some("bench") => bench(&args[1..]),
        Some("text-bench") => text_bench(&args[1..]),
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
  papyr-pdf info <file.pdf> [--password <pw>]
  papyr-pdf render <file.pdf> [--pages 1,3-5|all] [--scale 2] [--out <dir>] [--password <pw>]
  papyr-pdf text <file.pdf> [--pages 1,3-5|all] [--password <pw>]
  papyr-pdf bench <file.pdf> <out-dir> <max-pages>
  papyr-pdf text-bench <file.pdf> <out-dir> <max-pages>";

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

fn text(args: &[String]) -> Result<(), String> {
    let a = parse(args)?;
    let doc = open(&a.file, a.get("password"))?;
    let pages = page_list(a.get("pages").unwrap_or("all"), doc.page_count())?;
    for n in pages {
        let content = doc.text(n - 1).map_err(|e| format!("page {n}: {e}"))?;
        if doc.page_count() > 1 {
            println!("--- page {n} ---");
        }
        println!("{}", content.to_plain());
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

fn text_bench(args: &[String]) -> Result<(), String> {
    let [file, out, max] = args else {
        return Err(USAGE.into());
    };
    let max: usize = max.parse().map_err(|_| "max-pages must be a number")?;
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;

    let t = Instant::now();
    let doc = match Document::open(bytes, &OpenOptions::default()) {
        Ok(doc) => doc,
        Err(e) => {
            println!(
                r#"{{"ok":false,"error":{}}}"#,
                json_str(&format!("open: {e}"))
            );
            return Ok(());
        }
    };
    let open_ms = t.elapsed().as_secs_f64() * 1e3;

    let (mut pages, mut done) = (Vec::new(), Vec::new());
    for i in 0..doc.page_count().min(max) {
        let t = Instant::now();
        match doc.text(i) {
            Ok(content) => {
                let ms = t.elapsed().as_secs_f64() * 1e3;
                let items: Vec<String> = content
                    .items
                    .iter()
                    .map(|it| {
                        let dir = match it.direction {
                            Direction::Ltr => "ltr",
                            Direction::Rtl => "rtl",
                            Direction::Ttb => "ttb",
                        };
                        let t: Vec<String> = it.transform.iter().map(|v| num(*v)).collect();
                        format!(
                            r#"{{"str":{},"dir":"{dir}","w":{},"h":{},"t":[{}],"eol":{}}}"#,
                            json_str(&it.text),
                            num(it.width),
                            num(it.height),
                            t.join(","),
                            it.has_eol
                        )
                    })
                    .collect();
                pages.push(format!(
                    r#"{{"page":{},"items":[{}]}}"#,
                    i + 1,
                    items.join(",")
                ));
                done.push(format!(
                    r#"{{"page":{},"ms":{ms:.2},"items":{}}}"#,
                    i + 1,
                    content.items.len()
                ));
            }
            Err(e) => {
                let ms = t.elapsed().as_secs_f64() * 1e3;
                done.push(format!(
                    r#"{{"page":{},"ms":{ms:.2},"error":{}}}"#,
                    i + 1,
                    json_str(&e.to_string())
                ));
            }
        }
    }
    let path = Path::new(out).join("text.json");
    std::fs::write(&path, format!(r#"{{"pages":[{}]}}"#, pages.join(",")))
        .map_err(|e| e.to_string())?;
    println!(
        r#"{{"ok":true,"pages":{},"open_ms":{open_ms:.2},"rendered":[{}]}}"#,
        doc.page_count(),
        done.join(",")
    );
    Ok(())
}

/// A JSON number rounded to two decimals, as the pdf.js dump rounds.
fn num(v: f32) -> String {
    let r = (v as f64 * 100.0).round() / 100.0;
    if r.is_finite() {
        format!("{r}")
    } else {
        "0".into()
    }
}

/// A JSON string literal.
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
