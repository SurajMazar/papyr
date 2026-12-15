//! The `BrotliDecode` filter.
//!
//! Brotli joined PDF through a specification from the PDF Association. The
//! stream data is a plain Brotli stream (RFC 7932), and `DecodeParms` may
//! name a predictor exactly as for `FlateDecode`.

use crate::object::Dict;
use alloc::vec::Vec;

#[cfg(feature = "std")]
pub(crate) fn decode(data: &[u8], params: &Dict<'_>) -> Option<Vec<u8>> {
    use crate::filter::predictor;
    use std::io::Read;

    let mut decoded = Vec::new();
    let mut reader = brotli_decompressor::Decompressor::new(data, 4096);
    // A stream cut short or damaged at the end still yields what came before
    // the damage, as with `FlateDecode`.
    if reader.read_to_end(&mut decoded).is_err() && decoded.is_empty() {
        return None;
    }
    predictor::apply(decoded, params)
}

/// Without `std` there is no Brotli decoder, so the stream reads as
/// undecodable, as for any unsupported filter.
#[cfg(not(feature = "std"))]
pub(crate) fn decode(_: &[u8], _: &Dict<'_>) -> Option<Vec<u8>> {
    None
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::decode;
    use crate::object::Dict;

    // `printf 'hello hello hello hello' | brotli -c`
    const HELLO: &[u8] = &[
        0x1f, 0x16, 0x00, 0xf8, 0x8d, 0x94, 0x6e, 0xde, 0x44, 0x55, 0x86, 0x96, 0x6c, 0x20, 0x6f,
        0x21, 0x4f, 0x1c, 0xe0, 0x38,
    ];

    #[test]
    fn decodes_a_plain_stream() {
        assert_eq!(
            decode(HELLO, &Dict::empty()).as_deref(),
            Some(&b"hello hello hello hello"[..])
        );
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(decode(b"\xff\xff\xff\xff not brotli", &Dict::empty()), None);
    }
}
