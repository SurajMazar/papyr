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
    assemble(&objects)
}

/// A one-page PDF (200 x 100 pt) whose content stream is `content`, with two
/// fonts in its resources: `/F1` is Helvetica (WinAnsi), and `/F2` is
/// Times-Roman with code 32 remapped to `.notdef`, so its spaces have no
/// Unicode. `/F3` is a Chinese font that is not embedded and is encoded
/// with the predefined `GBK-EUC-H` CMap (`<B0A1>` is 啊).
pub fn text_pdf(content: &str) -> Vec<u8> {
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content.as_bytes());
    stream.extend_from_slice(b"\nendstream");
    assemble(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
           /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R >> >> >>"
            .to_vec(),
        stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman \
           /Encoding << /Type /Encoding /Differences [32 /.notdef] >> >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /GBK-EUC-H \
           /DescendantFonts [8 0 R] >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light \
           /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> \
           /FontDescriptor 9 0 R /DW 1000 >>"
            .to_vec(),
        b"<< /Type /FontDescriptor /FontName /STSong-Light /Flags 6 \
           /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 880 /Descent -120 \
           /CapHeight 880 /StemV 80 >>"
            .to_vec(),
    ])
}

/// A 200 × 100 pt page with a black bar from (20, 40) to (180, 60) and the
/// annotations `annots` (each a dictionary, written as PDF source).
pub fn annotated_pdf(annots: &[&str]) -> Vec<u8> {
    let content = b"0 0 0 rg 20 40 160 20 re f";
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    let refs: Vec<String> = (0..annots.len())
        .map(|i| format!("{} 0 R", 5 + i))
        .collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Annots [{}] >>",
            refs.join(" ")
        )
        .into_bytes(),
        stream,
    ];
    objects.extend(annots.iter().map(|a| a.as_bytes().to_vec()));
    assemble(&objects)
}

/// Numbers `objects` from 1 and writes them out with an index and trailer.
fn assemble(objects: &[Vec<u8>]) -> Vec<u8> {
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
