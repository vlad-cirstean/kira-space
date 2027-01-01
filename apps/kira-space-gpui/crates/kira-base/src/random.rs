//! Bytes from the system's random source. A failing source is an error, never a weak value.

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
    Ok(crate::digest::hex(&raw))
}
