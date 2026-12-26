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

/// The start and the end, line feed included, of the lines `selection` touches.
fn line_block(text: &str, selection: &Range<usize>) -> (Range<usize>, usize) {
    let block = lines(text, selection);
    let after = (block.end + 1).min(text.len());
    (block, after)
}

/// What Copy and Cut take with nothing selected: the caret lines, each with its line feed.
pub(crate) fn line_text(text: &str, carets: &[usize]) -> String {
    let mut starts: Vec<usize> = carets.iter().map(|&at| line_start(text, at)).collect();
    starts.sort_unstable();
    starts.dedup();
    starts
        .into_iter()
        .map(|at| format!("{}\n", &text[at..line_end(text, at)]))
        .collect()
}

/// Puts whole `lines` above the caret's line; the caret stays on its text.
pub(crate) fn paste_lines(text: &str, caret: usize, lines: String) -> Edit {
    let at = line_start(text, caret);
    let moved = caret + lines.len();
    Edit {
        range: at..at,
        text: lines,
        select: moved..moved,
    }
}

/// Drops the selected lines; the caret keeps its column on the line that takes their place.
pub(crate) fn delete_lines(text: &str, selection: Range<usize>) -> Option<Edit> {
    if text.is_empty() {
        return None;
    }
    let (block, after) = line_block(text, &selection);
    let range = match after == block.end {
        // The last line takes the line feed before it along.
        true => block.start.saturating_sub(1)..after,
        false => block.start..after,
    };
    let column = selection.start - block.start;
    // The line that takes the place: the one above the last line, else the one below. `from` is
    // where it is read, `caret` where it ends up.
    let (from, caret) = match after == block.end {
        true => (line_start(text, range.start), line_start(text, range.start)),
        false => (after, range.start),
    };
    let kept = line_end(text, from) - from;
    let at = caret + floor_boundary(&text[from..], column.min(kept));
    Some(Edit {
        range,
        text: String::new(),
        select: at..at,
    })
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Copies the selected lines above or below themselves; the selection follows the copy below.
pub(crate) fn duplicate_lines(text: &str, selection: Range<usize>, down: bool) -> Option<Edit> {
    let block = lines(text, &selection);
    let by = if down { block.len() + 1 } else { 0 };
    let held = &text[block.clone()];
    Some(Edit {
        text: format!("{held}\n{held}"),
        select: selection.start + by..selection.end + by,
        range: block,
    })
}

/// The indentation a text uses, as Monaco guesses it: tabs, else the step most lines move by.
/// `None` where no line is indented.
pub(crate) fn detect_indent(text: &str) -> Option<(usize, bool)> {
    const SIZES: [usize; 7] = [2, 4, 6, 8, 3, 5, 7];
    let (mut tabbed, mut spaced, mut previous) = (0, 0, 0);
    let mut steps = [0usize; 9];
    for line in text.lines().take(10_000) {
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if indent == line.len() {
            continue;
        }
        if line.starts_with('\t') {
            tabbed += 1;
            continue;
        }
        // One space is alignment, such as a block comment's stars.
        if indent > 1 {
            spaced += 1;
        }
        let step = indent.abs_diff(previous);
        if step < steps.len() {
            steps[step] += 1;
        }
        previous = indent;
    }
    if tabbed > spaced {
        return Some((4, true));
    }
    let mut best = None;
    for size in SIZES {
        if steps[size] > best.map_or(0, |b| steps[b]) {
            best = Some(size);
        }
    }
    best.map(|size| (size, false))
}

/// The bracket at or before `caret` and the one that closes it.
pub(crate) fn bracket_pair(text: &str, caret: usize) -> Option<[usize; 2]> {
    const PAIRS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];
    const SCAN: usize = 100_000;
    let bytes = text.as_bytes();
    [caret.checked_sub(1), Some(caret)]
        .into_iter()
        .flatten()
        .filter(|&at| at < bytes.len())
        .find_map(|at| {
            let here = bytes[at];
            let (open, close, forward) = PAIRS.iter().find_map(|&(o, c)| {
                (here == o)
                    .then_some((o, c, true))
                    .or_else(|| (here == c).then_some((o, c, false)))
            })?;
            let mut depth = 0usize;
            let mut step = |i: usize| {
                let b = bytes[i];
                if b == if forward { open } else { close } {
                    depth += 1;
                } else if b == if forward { close } else { open } {
                    depth -= 1;
                }
                depth == 0
            };
            let other = match forward {
                true => (at..bytes.len().min(at + SCAN)).find(|&i| step(i)),
                false => (at.saturating_sub(SCAN)..=at).rev().find(|&i| step(i)),
            }?;
            Some([at.min(other), at.max(other)])
        })
}

/// The other places the selection shows, or the places of the word at an empty one.
pub(crate) fn occurrences(text: &str, selection: &Range<usize>) -> Vec<Range<usize>> {
    const MOST: usize = 500;
    let word = selection.is_empty();
    let Some(held) = (match word {
        true => word_at(text, selection.start),
        false => Some(selection.clone()),
    }) else {
        return Vec::new();
    };
    let Some(needle) = text.get(held) else {
        return Vec::new();
    };
    if needle.trim().is_empty() || needle.len() > 200 || needle.contains('\n') {
        return Vec::new();
    }
    let bounded = |at: usize, end: usize| {
        !text[..at].chars().next_back().is_some_and(is_word)
            && !text[end..].chars().next().is_some_and(is_word)
    };
    text.match_indices(needle)
        .map(|(at, _)| at..at + needle.len())
        .filter(|m| !word || bounded(m.start, m.end))
        .filter(|m| word || *m != *selection)
        .take(MOST)
        .collect()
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

    #[test]
    fn delete_and_duplicate_keep_the_caret() {
        let apply = |text: &str, edit: Edit| {
            let mut out = text.to_owned();
            out.replace_range(edit.range, &edit.text);
            (out, edit.select)
        };
        let text = "ab\ncdé\nef";
        let gone = |range| apply(text, delete_lines(text, range).unwrap());
        assert_eq!(gone(4..4), ("ab\nef".to_owned(), 4..4));
        assert_eq!(gone(10..10), ("ab\ncdé".to_owned(), 5..5));
        assert_eq!(gone(1..1), ("cdé\nef".to_owned(), 1..1));
        let twice = |down| apply(text, duplicate_lines(text, 1..1, down).unwrap());
        assert_eq!(twice(true), ("ab\nab\ncdé\nef".to_owned(), 4..4));
        assert_eq!(twice(false).1, 1..1);
        assert_eq!(line_text(text, &[1, 2, 9]), "ab\nef\n");
    }

    #[test]
    fn indentation_and_marks_are_read_from_the_text() {
        assert_eq!(detect_indent("a:\n\tb\n\t\tc\n  d"), Some((4, true)));
        assert_eq!(
            detect_indent("a {\n    b {\n        c\n    }\n}"),
            Some((4, false))
        );
        assert_eq!(detect_indent("a\n  b\n    c\n  d"), Some((2, false)));
        assert_eq!(detect_indent("/*\n * a\n */"), None);
        assert_eq!(bracket_pair("f(a[1], {})", 2), Some([1, 10]));
        assert_eq!(bracket_pair("f(a[1], {})", 11), Some([1, 10]));
        assert_eq!(bracket_pair("(", 0), None);
        assert_eq!(occurrences("id id2 id", &(0..0)), vec![0..2, 7..9]);
        assert_eq!(occurrences("id id2 id", &(0..2)), vec![3..5, 7..9]);
    }
}
