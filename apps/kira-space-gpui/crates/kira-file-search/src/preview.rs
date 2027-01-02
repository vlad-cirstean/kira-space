//! The part of a long line shown beside a match.

use crate::utf16;

const MAX_BYTES: usize = 512;
const LEAD_BYTES: usize = 64;

pub(crate) struct Preview {
    pub(crate) text: String,
    pub(crate) match_start: usize,
    pub(crate) match_end: usize,
    pub(crate) truncated_start: bool,
    pub(crate) truncated_end: bool,
}

fn starts_character(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

/// `line` cut around the match at `start..end`, at character edges.
pub(crate) fn cut(line: &[u8], start: usize, end: usize) -> Preview {
    let (mut from, mut to) = (0, line.len());
    if line.len() > MAX_BYTES {
        from = start.saturating_sub(LEAD_BYTES);
        while from > 0 && !line.get(from).is_none_or(|b| starts_character(*b)) {
            from -= 1;
        }
        to = (from + MAX_BYTES).min(line.len());
        while to < line.len() && !line.get(to).is_none_or(|b| starts_character(*b)) {
            to += 1;
        }
    }
    let window = &line[from..to];
    Preview {
        text: utf16::lossy(window).into_owned(),
        match_start: utf16::units(&line[from..start]),
        // A match wider than the window ends with it.
        match_end: utf16::units(&line[from..end.min(to).max(from)]),
        truncated_start: from > 0,
        truncated_end: to < line.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_is_cut_at_character_edges() {
        let prefix = format!("{}あ{}", "a".repeat(301), "b".repeat(62));
        let line = format!("{prefix}TARGET{}い{}", "c".repeat(440), "d".repeat(100));
        let (start, end) = (prefix.len(), prefix.len() + "TARGET".len());
        // Both cuts of this line would fall inside a character.
        assert!(!line.is_char_boundary(start - LEAD_BYTES));
        assert!(!line.is_char_boundary(start - LEAD_BYTES - 1 + MAX_BYTES));

        let found = cut(line.as_bytes(), start, end);

        assert!(found.truncated_start && found.truncated_end);
        assert!(!found.text.contains(char::REPLACEMENT_CHARACTER));
        let units: Vec<u16> = found.text.encode_utf16().collect();
        let matched = String::from_utf16(&units[found.match_start..found.match_end]);
        assert_eq!(matched.ok().as_deref(), Some("TARGET"));
    }
}
