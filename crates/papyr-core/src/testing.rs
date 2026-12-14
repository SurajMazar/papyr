//! Builds small, valid PDFs in code for tests and examples, so the tests need
//! no fixture files.

/// A PDF with one page per `(width, height)` in points. Each page fills a
/// black 50×50 square whose lower-left corner is at (10, 10).
pub fn minimal_pdf(pages: &[(f32, f32)]) -> Vec<u8> {
    pdf_with(pages, |_| None)
}

/// Like [`minimal_pdf`], with `/Rotate` set on every page.
pub fn rotated_pdf(pages: &[(f32, f32)], rotate: i32) -> Vec<u8> {
    pdf_with(pages, |_| Some(format!("/Rotate {rotate}")))
}

fn pdf_with(pages: &[(f32, f32)], extra: impl Fn(usize) -> Option<String>) -> Vec<u8> {
    let content = b"0 0 0 rg 10 10 50 50 re f";
    let n = pages.len();
    // Objects: 1 catalog, 2 page tree, then a page and its content per page.
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
    for (i, (w, h)) in pages.iter().enumerate() {
        let extra = extra(i).unwrap_or_default();
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R {extra} >>",
                4 + 2 * i
            )
            .into_bytes(),
        );
        let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend_from_slice(content);
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
    }

    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}
