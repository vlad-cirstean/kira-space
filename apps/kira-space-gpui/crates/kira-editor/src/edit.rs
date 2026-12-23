//! The edit rules of keys the library lacks, as pure text operations. Offsets are bytes.

use std::ops::Range;

/// One replacement and the selection it leaves.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}

fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map_or(0, |at| at + 1)
}

/// The end of the line holding `offset`, before its line feed.
fn line_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |at| offset + at)
}

/// The whole lines a selection touches. A selection ending at a line start leaves that line out.
fn lines(text: &str, selection: &Range<usize>) -> Range<usize> {
    let mut end = selection.end;
    if end > selection.start && text[..end].ends_with('\n') {
        end -= 1;
    }
    line_start(text, selection.start)..line_end(text, end)
}

/// Comments every line with `token`, or uncomments them when all non-blank lines have it.
pub(crate) fn toggle_comment(text: &str, selection: Range<usize>, token: &str) -> Option<Edit> {
    let range = lines(text, &selection);
    let block: Vec<&str> = text[range.clone()].split('\n').collect();
    let indent_of = |line: &str| line.len() - line.trim_start().len();
    let filled = || block.iter().filter(|line| !line.trim().is_empty());
    let indent = filled().map(|line| indent_of(line)).min()?;
    let remove = filled().all(|line| line.trim_start().starts_with(token));

    // Per line: where it changes, how many bytes go and how many come.
    let mut changes = Vec::new();
    let mut out = String::new();
    let mut offset = range.start;
    for (i, line) in block.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.trim().is_empty() {
            out.push_str(line);
        } else if remove {
            let at = indent_of(line);
            let rest = &line[at + token.len()..];
            let space = usize::from(rest.starts_with(' '));
            out.push_str(&line[..at]);
            out.push_str(&rest[space..]);
            changes.push((offset + at, token.len() + space, 0));
        } else {
            out.push_str(&line[..indent]);
            out.push_str(token);
            out.push(' ');
            out.push_str(&line[indent..]);
            changes.push((offset + indent, 0, token.len() + 1));
        }
        offset += line.len() + 1;
    }

    let moved = |point: usize| {
        let (mut added, mut removed) = (0, 0);
        for &(at, gone, came) in &changes {
            if point > at || (point == at && came > 0 && selection.is_empty()) {
                added += came;
                removed += gone.min(point - at);
            }
        }
        point + added - removed
    };
    let select = moved(selection.start)..moved(selection.end);
    Some(Edit {
        range,
        text: out,
        select,
    })
}

/// Swaps the selected lines with the line above or below.
pub(crate) fn move_lines(text: &str, selection: Range<usize>, up: bool) -> Option<Edit> {
    let block = lines(text, &selection);
    if up {
        if block.start == 0 {
            return None;
        }
        let above = line_start(text, block.start - 1);
        let by = block.start - above;
        Some(Edit {
            range: above..block.end,
            text: format!(
                "{}\n{}",
                &text[block.clone()],
                &text[above..block.start - 1]
            ),
            select: selection.start - by..selection.end - by,
        })
    } else {
        if block.end == text.len() {
            return None;
        }
        let below = line_end(text, block.end + 1);
        let by = below - block.end;
        let len = text.len();
        Some(Edit {
            range: block.start..below,
            text: format!("{}\n{}", &text[block.end + 1..below], &text[block.clone()]),
            select: selection.start + by..(selection.end + by).min(len),
        })
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word around `offset`, or `None` between two non-word characters.
pub(crate) fn word_at(text: &str, offset: usize) -> Option<Range<usize>> {
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(offset, |(at, _)| at);
    let end = text[offset..]
        .find(|c| !is_word(c))
        .map_or(text.len(), |at| offset + at);
    (start < end).then_some(start..end)
}

/// The next occurrence of the active selection's text that no selection covers, wrapping.
pub(crate) fn next_occurrence(
    text: &str,
    active: &Range<usize>,
    selected: &[Range<usize>],
) -> Option<Range<usize>> {
    let needle = text
        .get(active.clone())
        .filter(|needle| !needle.is_empty())?;
    let from = selected.iter().map(|range| range.end).max()?;
    let free = |at: &usize| !selected.iter().any(|range| range.start == *at);
    let at = text[from..]
        .match_indices(needle)
        .map(|(at, _)| from + at)
        .chain(text.match_indices(needle).map(|(at, _)| at))
        .find(free)?;
    Some(at..at + needle.len())
}

/// The closing half of a character that wraps a selection when typed over it.
pub(crate) fn closing(open: &str) -> Option<&'static str> {
    Some(match open {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        "'" => "'",
        "\"" => "\"",
        "`" => "`",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edit: Edit) -> (String, Range<usize>) {
        let mut out = text.to_owned();
        out.replace_range(edit.range, &edit.text);
        (out, edit.select)
    }

    #[test]
    fn comment_toggles_at_the_shallowest_indent() {
        let text = "  a\n\n    b\nc";
        let (on, select) = apply(text, toggle_comment(text, 2..10, "--").expect("lines"));
        assert_eq!(on, "  -- a\n\n  --   b\nc");
        let (off, back) = apply(&on, toggle_comment(&on, select, "--").expect("lines"));
        assert_eq!((off.as_str(), back), (text, 2..10));
        // A selection ending at a line start leaves that line alone.
        let (one, _) = apply("a\nb", toggle_comment("a\nb", 0..2, "#").expect("line"));
        assert_eq!(one, "# a\nb");
        assert_eq!(toggle_comment("\n", 0..0, "#"), None);
    }

    #[test]
    fn lines_move_with_their_selection() {
        let text = "one\ntwo\nthree";
        let (up, select) = apply(text, move_lines(text, 5..6, true).expect("room"));
        assert_eq!((up.as_str(), select), ("two\none\nthree", 1..2));
        let (down, select) = apply(text, move_lines(text, 5..6, false).expect("room"));
        assert_eq!((down.as_str(), select), ("one\nthree\ntwo", 11..12));
        assert_eq!(move_lines(text, 0..0, true), None);
        assert_eq!(move_lines(text, 9..9, false), None);
    }

    #[test]
    fn next_occurrence_skips_selected_and_wraps() {
        let text = "id, id2, id";
        assert_eq!(word_at(text, 1), Some(0..2));
        assert_eq!(word_at(text, 3), None);
        let mut selected: Vec<_> = std::iter::once(0..2).collect();
        for expected in [4..6, 9..11] {
            let next = next_occurrence(text, &(0..2), &selected).expect("another");
            assert_eq!(next, expected);
            selected.push(next);
        }
        assert_eq!(next_occurrence(text, &(0..2), &selected), None);
        assert_eq!(
            next_occurrence(text, &(9..11), std::slice::from_ref(&(9..11))),
            Some(0..2)
        );
    }
}
