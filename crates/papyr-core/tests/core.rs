use papyr_core::testing::{self, minimal_pdf, rotated_pdf};
use papyr_core::{CancelToken, Document, Error, Limit, Limits, OpenOptions, RenderOptions};

fn open(bytes: Vec<u8>) -> Document {
    Document::open(bytes, &OpenOptions::default()).expect("opens")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn scale(s: f32) -> RenderOptions {
    RenderOptions {
        scale: s,
        ..Default::default()
    }
}

/// RGBA of the pixel at (x, y), counted from the top-left.
fn pixel(b: &papyr_core::Bitmap, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * b.width + x) * 4) as usize;
    b.data[i..i + 4].try_into().unwrap()
}

#[test]
fn reads_page_count_and_sizes() {
    let doc = open(minimal_pdf(&[(612.0, 792.0), (200.0, 100.0)]));
    assert_eq!(doc.page_count(), 2);
    let p = doc.page(1).unwrap();
    assert_eq!((p.width, p.height, p.rotation), (200.0, 100.0, 0));
}

#[test]
fn renders_at_scale_with_the_page_drawn_the_right_way_up() {
    let mut doc = open(minimal_pdf(&[(200.0, 200.0)]));
    let b = doc.render(0, &scale(1.0)).unwrap();
    assert_eq!((b.width, b.height), (200, 200));
    assert_eq!(b.data.len(), 200 * 200 * 4);
    // The square spans x 10..60 and y 10..60 from the bottom-left, so
    // y 140..190 from the top.
    assert_eq!(pixel(&b, 35, 165), [0, 0, 0, 255]);
    assert_eq!(pixel(&b, 35, 35), [255, 255, 255, 255]);

    let b2 = doc.render(0, &scale(2.0)).unwrap();
    assert_eq!((b2.width, b2.height), (400, 400));
    assert_eq!(pixel(&b2, 70, 330), [0, 0, 0, 255]);
}

#[test]
fn fractional_sizes_round_down() {
    let mut doc = open(minimal_pdf(&[(100.6, 50.4)]));
    let b = doc.render(0, &scale(1.0)).unwrap();
    assert_eq!((b.width, b.height), (100, 50));
}

#[test]
fn rotation_swaps_width_and_height() {
    let mut doc = open(rotated_pdf(&[(300.0, 100.0)], 90));
    let p = doc.page(0).unwrap();
    assert_eq!((p.width, p.height, p.rotation), (100.0, 300.0, 90));
    let b = doc.render(0, &scale(1.0)).unwrap();
    assert_eq!((b.width, b.height), (100, 300));
}

#[test]
fn rendering_again_gives_the_same_pixels() {
    let mut doc = open(minimal_pdf(&[(200.0, 200.0), (200.0, 200.0)]));
    let first = doc.render(0, &scale(1.0)).unwrap();
    doc.render(1, &scale(1.0)).unwrap();
    assert_eq!(doc.render(0, &scale(1.0)).unwrap(), first);
}

#[test]
fn transparent_background_stays_transparent() {
    let mut doc = open(minimal_pdf(&[(100.0, 100.0)]));
    let options = RenderOptions {
        background: [0, 0, 0, 0],
        ..scale(1.0)
    };
    let b = doc.render(0, &options).unwrap();
    assert_eq!(pixel(&b, 90, 10)[3], 0);
    assert_eq!(pixel(&b, 35, 65), [0, 0, 0, 255]);
}

#[test]
fn page_out_of_range() {
    let mut doc = open(minimal_pdf(&[(100.0, 100.0)]));
    assert_eq!(
        doc.page(1),
        Err(Error::PageOutOfRange { index: 1, count: 1 })
    );
    assert_eq!(
        doc.render(5, &scale(1.0)),
        Err(Error::PageOutOfRange { index: 5, count: 1 })
    );
}

#[test]
fn rejects_bytes_that_are_not_a_pdf() {
    for bytes in [Vec::new(), b"hello".to_vec(), vec![0u8; 4096]] {
        assert_eq!(
            Document::open(bytes, &OpenOptions::default()).err(),
            Some(Error::Invalid)
        );
    }
}

#[test]
fn recovers_from_a_wrong_startxref() {
    let mut bytes = minimal_pdf(&[(100.0, 100.0)]);
    let at = bytes.windows(9).rposition(|w| w == b"startxref").unwrap() + 10;
    let end = at
        + bytes[at..]
            .iter()
            .position(|b| !b.is_ascii_digit())
            .unwrap();
    bytes[at..end].fill(b'9');
    let mut doc = open(bytes);
    assert_eq!(doc.page_count(), 1);
    assert!(doc.render(0, &scale(1.0)).is_ok());
}

#[test]
fn recovers_when_the_index_and_trailer_are_cut_off() {
    let bytes = minimal_pdf(&[(100.0, 100.0), (100.0, 100.0)]);
    let xref = bytes.windows(4).rposition(|w| w == b"xref").unwrap();
    let doc = open(bytes[..xref].to_vec());
    assert_eq!(doc.page_count(), 2);
}

#[test]
fn file_size_limit() {
    let bytes = minimal_pdf(&[(100.0, 100.0)]);
    let len = bytes.len() as u64;
    let options = OpenOptions {
        limits: Limits {
            max_file_bytes: 100,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        Document::open(bytes, &options).err(),
        Some(Error::LimitExceeded {
            what: Limit::FileBytes,
            limit: 100,
            actual: len
        })
    );
}

#[test]
fn render_pixel_and_scale_limits() {
    let limits = Limits {
        max_render_pixels: 50_000,
        max_scale: 4.0,
        ..Default::default()
    };
    let options = OpenOptions {
        limits,
        ..Default::default()
    };
    let mut doc = Document::open(minimal_pdf(&[(200.0, 200.0)]), &options).unwrap();
    assert!(doc.render(0, &scale(1.0)).is_ok()); // 40,000 pixels
    assert_eq!(
        doc.render(0, &scale(2.0)),
        Err(Error::LimitExceeded {
            what: Limit::RenderPixels,
            limit: 50_000,
            actual: 160_000
        })
    );
    assert!(matches!(
        doc.render(0, &scale(8.0)),
        Err(Error::LimitExceeded {
            what: Limit::Scale,
            ..
        })
    ));
}

#[test]
fn rejects_scales_that_are_not_positive_numbers() {
    let mut doc = open(minimal_pdf(&[(100.0, 100.0)]));
    for s in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(
            matches!(doc.render(0, &scale(s)), Err(Error::InvalidScale(_))),
            "scale {s}"
        );
    }
}

#[test]
fn cancel_stops_a_render_that_has_not_started() {
    let mut doc = open(minimal_pdf(&[(100.0, 100.0)]));
    let token = CancelToken::new();
    let options = RenderOptions {
        cancel: Some(token.clone()),
        ..scale(1.0)
    };
    assert!(doc.render(0, &options).is_ok());
    token.cancel();
    assert_eq!(doc.render(0, &options), Err(Error::Cancelled));
}

#[test]
fn encrypted_with_a_user_password() {
    let bytes = fixture("aes256-user-papyr.pdf");
    assert_eq!(
        Document::open(bytes.clone(), &OpenOptions::default()).err(),
        Some(Error::PasswordRequired)
    );
    let wrong = OpenOptions {
        password: Some("nope".into()),
        ..Default::default()
    };
    assert_eq!(
        Document::open(bytes.clone(), &wrong).err(),
        Some(Error::WrongPassword)
    );
    let right = OpenOptions {
        password: Some("papyr".into()),
        ..Default::default()
    };
    let mut doc = Document::open(bytes, &right).unwrap();
    let b = doc.render(0, &scale(1.0)).unwrap();
    assert_eq!(pixel(&b, 35, 165), [0, 0, 0, 255]);
}

#[test]
fn encrypted_without_a_user_password_opens_directly() {
    let mut doc = open(fixture("rc4-128-no-user-password.pdf"));
    let b = doc.render(0, &scale(1.0)).unwrap();
    assert_eq!(pixel(&b, 35, 165), [0, 0, 0, 255]);
}

#[test]
fn documents_are_independent() {
    let mut a = open(minimal_pdf(&[(100.0, 100.0)]));
    let mut b = open(minimal_pdf(&[(300.0, 50.0)]));
    assert_eq!(a.render(0, &scale(1.0)).unwrap().width, 100);
    assert_eq!(b.render(0, &scale(1.0)).unwrap().width, 300);
}

/// hayro 0.10 hangs on a Type 3 glyph that draws its own font through the
/// page's resources: each glyph draws two more, 50 levels deep. pdf.js and
/// PDFium render the file in under half a second. Ignored until hayro limits
/// the total work (docs/upstream/hayro-type3-recursion.md); run it with
/// `cargo test -- --ignored` once that lands.
#[test]
#[ignore = "hangs in hayro 0.10"]
fn type3_glyph_recursing_through_page_resources_finishes() {
    let mut doc = open(fixture("type3-recursive-via-page-resources.pdf"));
    let started = std::time::Instant::now();
    assert!(doc.render(0, &scale(1.0)).is_ok());
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

// Text extraction. Expected values follow what PDF.js's getTextContent
// returns for the same content. The test PDFs use standard fonts, which only
// the `embed` feature provides.

#[cfg(feature = "embed-fonts")]
fn text_of(content: &str) -> papyr_core::TextContent {
    open(testing::text_pdf(content)).text(0).unwrap()
}

#[test]
#[cfg(feature = "embed-fonts")]
fn text_item_has_pdfjs_geometry() {
    let t = text_of("BT /F1 12 Tf 10 50 Td (Hello) Tj ET");
    assert_eq!(t.items.len(), 1);
    let item = &t.items[0];
    assert_eq!(item.text, "Hello");
    assert_eq!(item.direction, papyr_core::Direction::Ltr);
    let want = [12.0, 0.0, 0.0, 12.0, 10.0, 50.0];
    for (got, want) in item.transform.iter().zip(want) {
        assert!((got - want).abs() < 1e-3, "transform {:?}", item.transform);
    }
    assert!((item.height - 12.0).abs() < 1e-3);
    // Helvetica: H 722 + e 556 + l 222 + l 222 + o 556 = 2278 units.
    assert!(
        (item.width - 2.278 * 12.0).abs() < 1e-2,
        "width {}",
        item.width
    );
    assert!(!item.has_eol);
}

#[test]
#[cfg(feature = "embed-fonts")]
fn a_new_line_ends_the_item_before_it() {
    let t = text_of("BT /F1 12 Tf 10 70 Td (one) Tj 0 -14 Td (two) Tj ET");
    let parts: Vec<_> = t
        .items
        .iter()
        .map(|i| (i.text.as_str(), i.has_eol))
        .collect();
    assert_eq!(parts, [("one", true), ("two", false)]);
    assert_eq!(t.to_plain(), "one\ntwo");
}

#[test]
#[cfg(feature = "embed-fonts")]
fn gaps_become_spaces_by_size() {
    // A kern under 0.102 em joins; 0.3 em is a space inside the item; 2 em
    // is a separate " " item.
    let t = text_of("BT /F1 10 Tf 10 50 Td [(ab) -50 (cd) -300 (ef) -2000 (gh)] TJ ET");
    let texts: Vec<_> = t.items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["abcd ef", " ", "gh"]);
    assert_eq!(t.items[1].height, 0.0);
}

#[test]
#[cfg(feature = "embed-fonts")]
fn space_without_unicode_still_separates_words() {
    let t = text_of("BT /F2 10 Tf 10 50 Td (Words that count) Tj ET");
    assert_eq!(t.to_plain(), "Words that count");
}

#[test]
#[cfg(feature = "embed-fonts")]
fn fill_and_stroke_text_is_extracted_once() {
    let t = text_of("BT /F1 12 Tf 2 Tr 10 50 Td (Twice) Tj ET");
    assert_eq!(t.to_plain(), "Twice");
}

#[test]
#[cfg(feature = "embed-fonts")]
fn invisible_text_is_extracted() {
    // Render mode 3 is how OCR layers hide their text.
    let t = text_of("BT /F1 12 Tf 3 Tr 10 50 Td (Hidden) Tj ET");
    assert_eq!(t.to_plain(), "Hidden");
}

#[test]
#[cfg(feature = "embed-fonts")]
fn text_outside_the_page_is_dropped() {
    let t = text_of("BT /F1 12 Tf 10 50 Td (In) Tj 500 0 Td (Out) Tj ET");
    assert_eq!(t.to_plain().trim(), "In");
}

#[test]
#[cfg(feature = "embed-fonts")]
fn a_font_change_starts_a_new_item() {
    let t = text_of("BT /F1 12 Tf 10 50 Td (Big) Tj /F1 8 Tf (small) Tj ET");
    let texts: Vec<_> = t.items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["Big", "small"]);
}

#[test]
fn page_without_text_has_no_items() {
    let doc = open(testing::minimal_pdf(&[(100.0, 100.0)]));
    assert!(doc.text(0).unwrap().items.is_empty());
    assert!(matches!(doc.text(1), Err(Error::PageOutOfRange { .. })));
}

// Fonts supplied at run time.

#[test]
fn every_standard_font_is_found_by_its_postscript_name() {
    for font in papyr_core::STANDARD_FONTS {
        let name = font.postscript_name();
        let found = papyr_core::standard_font(name).expect(name);
        assert_eq!(found.postscript_name(), name);
    }
    assert!(papyr_core::standard_font("Arial").is_none());
}

#[test]
#[cfg(not(feature = "embed-fonts"))]
fn missing_fonts_are_reported_then_used_once_supplied() {
    let mut doc = open(testing::text_pdf("BT /F1 12 Tf 10 50 Td (Hello) Tj ET"));
    let needs = doc.needs(0).unwrap();
    let fonts: Vec<_> = needs.fonts.iter().map(|f| f.postscript_name()).collect();
    assert_eq!(fonts, ["Helvetica"]);
    assert!(needs.cmaps.is_empty());
    // Without the font, hayro draws no glyphs, so there is no text either.
    assert_eq!(doc.text(0).unwrap().to_plain(), "");
    let blank = doc.render(0, &scale(1.0)).unwrap();

    let helvetica = include_bytes!("../../../assets/fonts/Helvetica.pfb").to_vec();
    doc.add_font(papyr_core::StandardFont::Helvetica, helvetica);
    assert!(doc.needs(0).unwrap().is_empty());
    assert_eq!(doc.text(0).unwrap().to_plain(), "Hello");
    // The cache was reset, so the page is drawn again with the font.
    assert_ne!(doc.render(0, &scale(1.0)).unwrap(), blank);
}

#[test]
#[cfg(feature = "embed-fonts")]
fn no_fonts_are_needed_when_they_are_built_in() {
    let doc = open(testing::text_pdf("BT /F1 12 Tf 10 50 Td (Hello) Tj ET"));
    assert!(doc.needs(0).unwrap().fonts.is_empty());
}

#[test]
fn view_box_is_the_visible_area_in_user_space() {
    let doc = open(minimal_pdf(&[(200.0, 100.0)]));
    assert_eq!(doc.page(0).unwrap().view_box, [0.0, 0.0, 200.0, 100.0]);
}

#[test]
#[cfg(not(feature = "embed-cmaps"))]
fn missing_cmaps_are_reported_then_used_once_supplied() {
    let mut doc = open(testing::text_pdf("BT /F3 12 Tf 10 50 Td <B0A1> Tj ET"));
    let needs = doc.needs(0).unwrap();
    assert!(needs.cmaps.contains(&"GBK-EUC-H"), "{needs:?}");
    for name in needs.cmaps {
        let path = format!(
            "{}/../../assets/cmaps/{name}.cmap",
            env!("CARGO_MANIFEST_DIR")
        );
        assert!(doc.add_cmap(name, std::fs::read(path).unwrap()));
    }
    // A CMap may build on another, so ask until nothing is missing.
    let needs = doc.needs(0).unwrap();
    assert!(needs.cmaps.is_empty(), "{needs:?}");
    assert!(!doc.add_cmap("Not-A-CMap", vec![]));
}

fn annotated(annots: &[&str]) -> papyr_core::Bitmap {
    open(papyr_core::testing::annotated_pdf(annots))
        .render(0, &scale(1.0))
        .unwrap()
}

/// Upper left, upper right, lower left, lower right: x 10–190, y 30–70.
const QUAD: &str = "/QuadPoints [10 70 190 70 10 30 190 30]";

#[test]
fn a_highlight_without_an_appearance_multiplies_its_colour() {
    let b = annotated(&[&format!(
        "<< /Type /Annot /Subtype /Highlight /Rect [10 30 190 70] {QUAD} >>"
    )]);
    // Yellow over white, black stays black, white outside.
    assert_eq!(pixel(&b, 15, 65), [255, 255, 0, 255]);
    assert_eq!(pixel(&b, 100, 50), [0, 0, 0, 255]);
    assert_eq!(pixel(&b, 195, 50), [255, 255, 255, 255]);
}

#[test]
fn highlight_colour_opacity_and_corner_order() {
    // Corners in the specification's counter-clockwise order, half-opaque blue.
    let b = annotated(&[
        "<< /Type /Annot /Subtype /Highlight /Rect [10 30 190 70] /C [0 0 1] /CA 0.5 \
         /QuadPoints [10 30 190 30 190 70 10 70] >>",
    ]);
    let p = pixel(&b, 15, 65);
    assert!(
        p[0].abs_diff(128) <= 1 && p[1].abs_diff(128) <= 1 && p[2] == 255,
        "{p:?}"
    );
}

#[test]
fn underline_and_strike_out_are_one_point_lines() {
    let b = annotated(&[
        &format!("<< /Type /Annot /Subtype /Underline /Rect [10 30 190 70] /C [1 0 0] {QUAD} >>"),
        &format!("<< /Type /Annot /Subtype /StrikeOut /Rect [10 30 190 70] /C [0 0 1] {QUAD} >>"),
    ]);
    // The underline runs 30.8–31.8 pt up, so pixel row 68 is mostly red.
    let u = pixel(&b, 100, 68);
    assert!(u[0] == 255 && u[1] < 80 && u[2] < 80, "{u:?}");
    assert_eq!(pixel(&b, 100, 66), [255, 255, 255, 255]);
    // The strike-out runs 49.5–50.5 pt up: half of pixel rows 49 and 50.
    for row in [49, 50] {
        let s = pixel(&b, 15, row);
        assert!(
            s[0].abs_diff(128) <= 1 && s[1].abs_diff(128) <= 1 && s[2] == 255,
            "{s:?}"
        );
    }
    assert_eq!(pixel(&b, 15, 48), [255, 255, 255, 255]);
}

#[test]
fn markup_with_an_appearance_or_hidden_is_left_to_hayro() {
    let b = annotated(&[
        &format!(
            "<< /Type /Annot /Subtype /Highlight /Rect [10 30 190 70] {QUAD} /AP << /N 7 0 R >> >>"
        ),
        &format!("<< /Type /Annot /Subtype /Highlight /Rect [10 30 190 70] {QUAD} /F 2 >>"),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Length 0 >>\nstream\n\nendstream",
    ]);
    assert_eq!(pixel(&b, 15, 65), [255, 255, 255, 255]);
}
