use base64::Engine as _;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};

use super::CellFormat;

/// As the browser's `atob`: padding optional, trailing bits ignored.
const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

fn shaped(value: &str, extra: [u8; 2]) -> bool {
    let body = value.trim_end_matches('=');
    !body.is_empty()
        && value.len() - body.len() <= 2
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}

pub(super) fn is_base64_std(value: &str) -> bool {
    shaped(value, *b"+/")
}

pub(super) fn is_base64_url(value: &str) -> bool {
    shaped(value, *b"_-")
}

/// The bytes of standard or URL-safe base64, `None` when it is neither.
pub(super) fn base64_bytes(value: &str) -> Option<Vec<u8>> {
    let standard = if is_base64_std(value) {
        value.to_owned()
    } else if is_base64_url(value) {
        value.replace('-', "+").replace('_', "/")
    } else {
        return None;
    };
    LENIENT.decode(standard).ok()
}

fn hex_bytes(value: &str) -> Option<Vec<u8>> {
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value)
        .as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let nibble = |b: u8| char::from(b).to_digit(16);
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::try_from(nibble(pair[0])? * 16 + nibble(pair[1])?).ok())
        .collect()
}

/// `None` when the bytes are not UTF-8 text.
pub fn decode_to_text(format: CellFormat, text: &str) -> Option<String> {
    let value = text.trim();
    if value.is_empty() {
        return Some(String::new());
    }
    let bytes = match format {
        CellFormat::Hex => hex_bytes(value)?,
        _ => base64_bytes(value)?,
    };
    String::from_utf8(bytes).ok()
}

/// Edited text back in the cell's encoding; only a `0x` prefix of `previous` is kept.
pub fn encode_from_text(format: CellFormat, text: &str, previous: &str) -> String {
    if format != CellFormat::Hex {
        return STANDARD.encode(text);
    }
    let previous = previous.trim();
    let mut out = if previous.starts_with("0x") || previous.starts_with("0X") {
        String::from("0x")
    } else {
        String::new()
    };
    for byte in text.bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
