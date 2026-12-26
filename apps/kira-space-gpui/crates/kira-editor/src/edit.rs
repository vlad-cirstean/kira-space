//! The edit rules of keys the library lacks, as pure text operations. Offsets are bytes.

use std::ops::Range;

/// One replacement and the selection it leaves.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}

/// One replacement over several carets, and the selections it leaves, the active one first.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LineEdit {
    pub range: Range<usize>,
    pub text: String,
    pub selections: Vec<Range<usize>>,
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

/// The lines of the selections `members` name, in text order.
struct Group {
    lines: Range<usize>,
    members: Vec<usize>,
}

/// The lines of every selection, in text order. Selections on one line share a group, and with
/// `adjacent` so do neighbouring lines.
fn line_groups(text: &str, selections: &[Range<usize>], adjacent: bool) -> Vec<Group> {
    let mut order: Vec<usize> = (0..selections.len()).collect();
    order.sort_by_key(|&i| selections[i].start);
    let mut groups: Vec<Group> = Vec::new();
    for i in order {
        let block = lines(text, &selections[i]);
        match groups.last_mut() {
            Some(last) if block.start <= last.lines.end + usize::from(adjacent) => {
                last.lines.end = last.lines.end.max(block.end);
                last.members.push(i);
            }
            _ => groups.push(Group {
                lines: block,
                members: vec![i],
            }),
        }
    }
    groups
}

/// Drops the lines of every selection; each caret keeps its column on the line that takes their
/// place. `selections` has the active one first.
pub(crate) fn delete_lines(text: &str, selections: &[Range<usize>]) -> Option<LineEdit> {
    if text.is_empty() || selections.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut carets = Vec::new();
    let (mut first, mut end, mut removed) = (0, 0, 0);
    for (i, group) in line_groups(text, selections, true).into_iter().enumerate() {
        let block = group.lines;
        let after = (block.end + 1).min(text.len());
        let last = after == block.end;
        // The last line takes the line feed before it along.
        let gone = match last {
            true => block.start.saturating_sub(1)..after,
            false => block.start..after,
        };
        let column = selections[group.members[0]].start - block.start;
        // The line that takes the place: the one above the last line, else the one below. `from`
        // is where it is read, `caret` where it ends up.
        let (from, caret) = match last {
            true => {
                let above = line_start(text, gone.start);
                (above, above - removed)
            }
            false => (after, gone.start - removed),
        };
        let kept = line_end(text, from) - from;
        let at = caret + floor_boundary(&text[from..], column.min(kept));
        // The active selection's caret goes first.
        match group.members.contains(&0) {
            true => carets.insert(0, at..at),
            false => carets.push(at..at),
        }
        if i == 0 {
            first = gone.start;
        } else {
            out.push_str(&text[end..gone.start]);
        }
        end = gone.end;
        removed += gone.len();
    }
    Some(LineEdit {
        range: first..end,
        text: out,
        selections: carets,
    })
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Copies the lines of every selection above or below themselves, a shared line once; with `down`
/// the selections follow the copy below. `selections` has the active one first.
pub(crate) fn duplicate_lines(
    text: &str,
    selections: &[Range<usize>],
    down: bool,
) -> Option<LineEdit> {
    let groups = line_groups(text, selections, false);
    let range = groups.first()?.lines.start..groups.last()?.lines.end;
    let mut moved = selections.to_vec();
    let mut out = String::new();
    let (mut end, mut added) = (range.start, 0);
    for group in groups {
        let block = group.lines;
        out.push_str(&text[end..block.start]);
        let held = &text[block.clone()];
        out.push_str(held);
        out.push('\n');
        out.push_str(held);
        let by = added + if down { block.len() + 1 } else { 0 };
        for i in group.members {
            moved[i] = selections[i].start + by..selections[i].end + by;
        }
        added += block.len() + 1;
        end = block.end;
    }
    Some(LineEdit {
        range,
        text: out,
        selections: moved,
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
    matches(text, needle, word)
        .filter(|m| word || *m != *selection)
        .take(MOST)
        .collect()
}

/// Whether no word character touches `range`.
fn is_whole_word(text: &str, range: &Range<usize>) -> bool {
    !text[..range.start].chars().next_back().is_some_and(is_word)
        && !text[range.end..].chars().next().is_some_and(is_word)
}

/// Every place `needle` shows; with `whole`, only those that are a whole word.
pub(crate) fn matches<'a>(
    text: &'a str,
    needle: &'a str,
    whole: bool,
) -> impl Iterator<Item = Range<usize>> + 'a {
    text.match_indices(needle)
        .map(|(at, _)| at..at + needle.len())
        .filter(move |m| !whole || is_whole_word(text, m))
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

/// The next occurrence of the active selection's text that no selection covers, wrapping; with
/// `whole`, a whole word only.
pub(crate) fn next_occurrence(
    text: &str,
    active: &Range<usize>,
    selected: &[Range<usize>],
    whole: bool,
) -> Option<Range<usize>> {
    let needle = text
        .get(active.clone())
        .filter(|needle| !needle.is_empty())?;
    let from = selected.iter().map(|range| range.end).max()?;
    let free = |found: &Range<usize>| !selected.iter().any(|range| range.start == found.start);
    text[from..]
        .match_indices(needle)
        .map(|(at, _)| from + at..from + at + needle.len())
        .filter(|found| !whole || is_whole_word(text, found))
        .chain(matches(text, needle, whole))
        .find(free)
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
            let next = next_occurrence(text, &(0..2), &selected, false).expect("another");
            assert_eq!(next, expected);
            selected.push(next);
        }
        assert_eq!(next_occurrence(text, &(0..2), &selected, false), None);
        assert_eq!(
            next_occurrence(text, &(9..11), std::slice::from_ref(&(9..11)), false),
            Some(0..2)
        );
        // A whole word passes over `id2`.
        let first = std::slice::from_ref(&(0..2));
        assert_eq!(next_occurrence(text, &(0..2), first, true), Some(9..11));
    }

    fn caret(at: usize) -> Range<usize> {
        at..at
    }

    #[test]
    fn delete_and_duplicate_keep_the_carets() {
        let apply = |text: &str, edit: LineEdit| {
            let mut out = text.to_owned();
            out.replace_range(edit.range, &edit.text);
            (out, edit.selections)
        };
        let one = std::slice::from_ref::<Range<usize>>;
        let text = "ab\ncdé\nef";
        let gone = |range| apply(text, delete_lines(text, one(&range)).unwrap());
        assert_eq!(gone(4..4), ("ab\nef".to_owned(), vec![caret(4)]));
        assert_eq!(gone(10..10), ("ab\ncdé".to_owned(), vec![caret(5)]));
        assert_eq!(gone(1..1), ("cdé\nef".to_owned(), vec![caret(1)]));
        let twice = |down| apply(text, duplicate_lines(text, one(&(1..1)), down).unwrap());
        assert_eq!(twice(true), ("ab\nab\ncdé\nef".to_owned(), vec![caret(4)]));
        assert_eq!(twice(false).1, vec![caret(1)]);
        assert_eq!(line_text(text, &[1, 2, 9]), "ab\nef\n");

        // Several carets: the active one first, neighbouring lines deleted as one.
        let text = "a1\nb2\nc3\nd4\ne5";
        let gone = |carets: &[Range<usize>]| apply(text, delete_lines(text, carets).unwrap());
        assert_eq!(
            gone(&[13..13, 1..1, 7..7]),
            ("b2\nd4".to_owned(), vec![4..4, 1..1, 4..4])
        );
        assert_eq!(
            gone(&[1..1, 4..4]),
            ("c3\nd4\ne5".to_owned(), vec![caret(1)])
        );
        // Two carets on one line copy it once; neighbouring lines copy apart.
        let copied = apply(
            text,
            duplicate_lines(text, &[3..3, 0..0, 1..1], true).unwrap(),
        );
        assert_eq!(
            copied,
            (
                "a1\na1\nb2\nb2\nc3\nd4\ne5".to_owned(),
                vec![9..9, 3..3, 4..4]
            )
        );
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
