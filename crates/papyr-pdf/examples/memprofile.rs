//! Measures how much heap papyr uses to open a file and render its pages.
//!
//! `cargo run --release -p papyr-pdf --example memprofile -- [--scale 1.5] [--pages N] <pdf>...`
//!
//! For each file it prints the heap held after opening, then for each page
//! the peak heap while drawing it, the heap still held after the bitmap is
//! dropped, and the time. In WebAssembly the engine's memory never shrinks,
//! so the highest peak is roughly what the worker holds.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use papyr_pdf::{Document, OpenOptions, RenderOptions};

struct Counting;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size > layout.size() {
                let now =
                    CURRENT.fetch_add(new_size - layout.size(), Relaxed) + new_size - layout.size();
                PEAK.fetch_max(now, Relaxed);
            } else {
                CURRENT.fetch_sub(layout.size() - new_size, Relaxed);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn mb(b: usize) -> f64 {
    b as f64 / 1_048_576.0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut scale = 1.5f32;
    let mut max_pages = usize::MAX;
    let mut files = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--scale" => scale = args.next().and_then(|v| v.parse().ok()).expect("--scale N"),
            "--pages" => max_pages = args.next().and_then(|v| v.parse().ok()).expect("--pages N"),
            _ => files.push(a),
        }
    }
    println!("file\topen_mb\tpeak_mb\theld_mb\tbitmap_mb\tms\tpages");
    for path in files {
        let data = std::fs::read(&path).expect("read");
        let size = data.len();
        let base = CURRENT.load(Relaxed);
        PEAK.store(base, Relaxed);
        let mut doc = match Document::open(data, &OpenOptions::default()) {
            Ok(d) => d,
            Err(e) => {
                println!("{path}\topen failed: {e}");
                continue;
            }
        };
        let open = CURRENT.load(Relaxed) - base;
        let (mut peak, mut held, mut bitmap, mut ms) = (0usize, 0usize, 0usize, 0f64);
        let pages = doc.page_count().min(max_pages);
        let options = RenderOptions {
            scale,
            ..Default::default()
        };
        for i in 0..pages {
            let t = Instant::now();
            match doc.render(i, &options) {
                Ok(b) => {
                    ms += t.elapsed().as_secs_f64() * 1000.0;
                    bitmap = bitmap.max(b.data.len());
                }
                Err(e) => eprintln!("{path} page {}: {e}", i + 1),
            }
            peak = peak.max(PEAK.load(Relaxed) - base);
            held = held.max(CURRENT.load(Relaxed) - base);
        }
        let name = std::path::Path::new(&path)
            .file_name()
            .unwrap()
            .to_string_lossy();
        println!(
            "{name}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.0}\t{pages} ({:.1} MB file)",
            mb(open),
            mb(peak),
            mb(held),
            mb(bitmap),
            ms,
            mb(size)
        );
        drop(doc);
    }
}
