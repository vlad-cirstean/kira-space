//! How a colour and a length are written in the trees a test reads.

use gpui::Rgba;

/// `#rrggbb`, or `#rrggbbaa` when not opaque.
pub fn hex(c: impl Into<Rgba>) -> String {
    let c = c.into();
    let byte = |v: f32| (v * 255.0).round() as u8;
    let (r, g, b, a) = (byte(c.r), byte(c.g), byte(c.b), byte(c.a));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// Two decimals; zero never carries a sign.
pub fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0 + 0.0
}
