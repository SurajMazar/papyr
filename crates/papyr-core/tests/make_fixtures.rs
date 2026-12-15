//! Writes the unencrypted source for the committed fixtures. Run with
//! `cargo test -p papyr-core --test make_fixtures -- --ignored`, then encrypt
//! it as tests/fixtures/README.md says.
#[test]
#[ignore]
fn write_plain_fixture() {
    let pdf = papyr_core::testing::minimal_pdf(&[(200.0, 200.0)]);
    std::fs::write(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/plain.pdf"),
        pdf,
    )
    .unwrap();
}

/// A page that needs assets the file does not hold: Helvetica and Times are
/// not embedded, and the Chinese text is GBK-encoded through the predefined
/// GBK-EUC-H CMap. The browser package's tests watch them load on demand.
#[test]
#[ignore]
fn write_fonts_and_cmap_fixture() {
    let pdf = papyr_core::testing::text_pdf(
        "BT /F1 18 Tf 10 64 Td (Hello papyr) Tj ET \
         BT /F2 14 Tf 10 40 Td (Times text) Tj ET \
         BT /F3 18 Tf 10 12 Td <c4e3bac3> Tj ET",
    );
    std::fs::write(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fonts-and-cmap.pdf"
        ),
        pdf,
    )
    .unwrap();
}
