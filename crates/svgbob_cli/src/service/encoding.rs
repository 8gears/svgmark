//! Kroki's diagram encoding: zlib deflate, then base64url.

use base64::alphabet::URL_SAFE;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::DecodePaddingMode;
use base64::Engine;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{Read, Write};

// kroki's own examples are padded (Python urlsafe_b64encode), most JS encoders are not
const BASE64URL: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Debug, PartialEq)]
pub enum DecodeError {
    Base64,
    Deflate,
    Utf8,
    TooLarge,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Base64 => "not base64url",
            Self::Deflate => "not deflate compressed",
            Self::Utf8 => "not utf-8",
            Self::TooLarge => "decompressed diagram is too large",
        })
    }
}

pub fn encode(text: &str) -> String {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(text.as_bytes()).expect("writing to a Vec");
    BASE64URL.encode(z.finish().expect("writing to a Vec"))
}

/// Decodes at most `max_len` bytes of diagram: the output of a small deflate stream can be
/// a thousand times its size.
pub fn decode(encoded: &str, max_len: usize) -> Result<String, DecodeError> {
    let compressed = BASE64URL
        .decode(encoded.trim())
        .map_err(|_| DecodeError::Base64)?;
    // zlib is what kroki documents; raw deflate is what some clients send instead
    let bytes = inflate(ZlibDecoder::new(&compressed[..]), max_len).or_else(|e| match e {
        DecodeError::Deflate => inflate(DeflateDecoder::new(&compressed[..]), max_len),
        e => Err(e),
    })?;
    String::from_utf8(bytes).map_err(|_| DecodeError::Utf8)
}

fn inflate(reader: impl Read, max_len: usize) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::new();
    reader
        .take(max_len as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| DecodeError::Deflate)?;
    if out.len() > max_len {
        return Err(DecodeError::TooLarge);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // https://docs.kroki.io/kroki/setup/encode-diagram/
    const KROKI_EXAMPLE: &str = "eNpLyUwvSizIUHBXqPZIzcnJ17ULzy_KSakFAGxACMY=";

    #[test]
    fn decodes_kroki_documented_example() {
        assert_eq!(
            decode(KROKI_EXAMPLE, 1024).unwrap(),
            "digraph G {Hello->World}"
        );
        assert_eq!(
            decode(KROKI_EXAMPLE.trim_end_matches('='), 1024).unwrap(),
            "digraph G {Hello->World}"
        );
    }

    #[test]
    fn encodes_like_kroki() {
        assert_eq!(
            encode("digraph G {Hello->World}"),
            KROKI_EXAMPLE.trim_end_matches('=')
        );
    }

    #[test]
    fn round_trips_unicode() {
        let text = "┌─┐ {a}\n│é│ ü\n└─┘\n";
        assert_eq!(decode(&encode(text), 1024).unwrap(), text);
    }

    #[test]
    fn accepts_raw_deflate() {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), Compression::best());
        z.write_all(b"o--->").unwrap();
        let encoded = BASE64URL.encode(z.finish().unwrap());
        assert_eq!(decode(&encoded, 1024).unwrap(), "o--->");
    }

    #[test]
    fn rejects_bombs_and_garbage() {
        let bomb = encode(&" ".repeat(10_000_000));
        assert!(bomb.len() < 20_000);
        assert_eq!(decode(&bomb, 65536), Err(DecodeError::TooLarge));
        assert_eq!(decode("!!!", 10), Err(DecodeError::Base64));
        assert_eq!(decode("aGVsbG8", 10), Err(DecodeError::Deflate));
    }
}
