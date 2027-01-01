//! Bytes from the system's random source. A failing source is an error, never a weak value.

use std::fmt::Write as _;

pub type Error = getrandom::Error;

pub fn bytes<const N: usize>() -> Result<[u8; N], Error> {
    let mut out = [0; N];
    getrandom::fill(&mut out)?;
    Ok(out)
}

/// `n` random bytes as `2n` lower-case hex digits.
pub fn hex(n: usize) -> Result<String, Error> {
    let mut raw = vec![0; n];
    getrandom::fill(&mut raw)?;
    let mut out = String::with_capacity(2 * n);
    for byte in raw {
        // Writing to a String cannot fail.
        let _written = write!(out, "{byte:02x}");
    }
    Ok(out)
}
