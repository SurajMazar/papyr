//! Opens arbitrary bytes and extracts the text of the first two pages. Must
//! never panic.
#![no_main]
use libfuzzer_sys::fuzz_target;
use papyr_core::{Document, OpenOptions};

fuzz_target!(|data: &[u8]| {
    if let Ok(doc) = Document::open(data.to_vec(), &OpenOptions::default()) {
        for i in 0..doc.page_count().min(2) {
            let _ = doc.text(i);
        }
    }
});
