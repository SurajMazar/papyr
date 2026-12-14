//! Opens one PDF with lopdf and with pdf-rs and prints the page count each
//! reports, to compare how forgiving existing Rust parsers are.
//!
//! usage: parse-bench <file.pdf>
use std::panic::catch_unwind;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    std::panic::set_hook(Box::new(|_| {}));
    let bytes = std::fs::read(&path).expect("read");

    let b = bytes.clone();
    let t = Instant::now();
    let lo = catch_unwind(move || lopdf::Document::load_mem(&b).map(|d| d.get_pages().len()));
    let lo_ms = t.elapsed().as_secs_f64() * 1e3;

    let t = Instant::now();
    let rs = catch_unwind(move || {
        pdf::file::FileOptions::cached()
            .load(bytes)
            .map(|f| f.num_pages() as usize)
    });
    let rs_ms = t.elapsed().as_secs_f64() * 1e3;

    println!(
        r#"{{"lopdf":{},"lopdf_ms":{lo_ms:.2},"pdfrs":{},"pdfrs_ms":{rs_ms:.2}}}"#,
        pages(lo.map(|r| r.map_err(|e| e.to_string()))),
        pages(rs.map(|r| r.map_err(|e| e.to_string())))
    );
}

fn pages(r: std::thread::Result<Result<usize, String>>) -> String {
    match r {
        Ok(Ok(n)) => n.to_string(),
        Ok(Err(_)) => "\"error\"".into(),
        Err(_) => "\"panic\"".into(),
    }
}
