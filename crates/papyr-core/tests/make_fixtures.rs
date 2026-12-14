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
