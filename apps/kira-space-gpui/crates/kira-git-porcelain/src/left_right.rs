//! `rev-list --left-right --count`.

use crate::path::wire_text;
use crate::{Result, invalid};

/// `<left>\t<right>`: left counts commits of the first side only.
pub fn parse_left_right_count(stdout: &[u8]) -> Result<(i64, i64)> {
    let line = wire_text(stdout);
    let line = line.trim();
    let parts: Vec<&str> = line.split('\t').collect();
    let [left, right] = parts[..] else {
        return Err(invalid!(
            "porcelain: left-right count {line:?} has {} fields, want 2",
            parts.len()
        ));
    };
    let count = |text: &str, side: &str| {
        text.parse()
            .map_err(|e| invalid!("porcelain: left-right count: {side}: {e}"))
    };
    Ok((count(left, "left")?, count(right, "right")?))
}
