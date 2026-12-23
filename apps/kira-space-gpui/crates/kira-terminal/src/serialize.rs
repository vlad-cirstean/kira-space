//! A screen written out as text and SGR escapes, so another window's terminal replays it: the
//! scrollback and screen rows, the colours and attributes, and the cursor's place.

use std::fmt::Write as _;

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::Color;

const ATTRIBUTES: [(Flags, u8); 7] = [
    (Flags::BOLD, 1),
    (Flags::DIM, 2),
    (Flags::ITALIC, 3),
    (Flags::UNDERLINE, 4),
    (Flags::INVERSE, 7),
    (Flags::HIDDEN, 8),
    (Flags::STRIKEOUT, 9),
];

/// `base` is 30 for the foreground and 40 for the background.
fn colour(out: &mut String, colour: Color, base: u16) {
    match colour {
        Color::Named(named) => {
            let at = named as usize;
            if at < 8 {
                write!(out, ";{}", usize::from(base) + at).ok();
            } else if at < 16 {
                write!(out, ";{}", usize::from(base) + 60 + at - 8).ok();
            }
            // Default, cursor and dim colours have no code of their own: the default stands.
        }
        Color::Indexed(at) => {
            write!(out, ";{};5;{at}", base + 8).ok();
        }
        Color::Spec(rgb) => {
            write!(out, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b).ok();
        }
    }
}

fn style(cell: &Cell) -> String {
    let mut out = String::new();
    for (flag, code) in ATTRIBUTES {
        if cell.flags.contains(flag) {
            write!(out, ";{code}").ok();
        }
    }
    colour(&mut out, cell.fg, 30);
    colour(&mut out, cell.bg, 40);
    out
}

/// One row, and whether it runs on into the next.
fn row<T>(term: &Term<T>, line: Line) -> (String, bool) {
    let cells = &term.grid()[line];
    let columns = term.columns();
    let wraps = cells[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
    let blank = |cell: &Cell| cell.c == ' ' && style(cell).is_empty();
    let used = if wraps {
        columns
    } else {
        (0..columns)
            .rev()
            .find(|at| !blank(&cells[Column(*at)]))
            .map_or(0, |at| at + 1)
    };
    let (mut out, mut current) = (String::new(), String::new());
    for at in 0..used {
        let cell = &cells[Column(at)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let next = style(cell);
        if next != current {
            write!(out, "\x1b[0{next}m").ok();
            current = next;
        }
        out.push(cell.c);
        out.extend(cell.zerowidth().into_iter().flatten());
    }
    if !current.is_empty() {
        out.push_str("\x1b[0m");
    }
    (out, wraps)
}

/// The newest rows that fit `max_bytes`, ending with the cursor put back.
pub(crate) fn serialize<T>(term: &Term<T>, max_bytes: usize) -> String {
    let top = -i32::try_from(term.history_size()).unwrap_or(i32::MAX);
    let bottom = i32::try_from(term.screen_lines()).unwrap_or(i32::MAX) - 1;
    let cursor = term.grid().cursor.point;
    let place = format!("\x1b[{};{}H", cursor.line.0 + 1, cursor.column.0 + 1);
    let mut left = max_bytes.saturating_sub(place.len());
    let mut rows = Vec::new();
    for line in (top..=bottom).rev() {
        let (mut text, wraps) = row(term, Line(line));
        if line != bottom && !wraps {
            text.push_str("\r\n");
        }
        let Some(rest) = left.checked_sub(text.len()) else {
            break;
        };
        left = rest;
        rows.push(text);
    }
    rows.reverse();
    let mut out = rows.concat();
    out.push_str(&place);
    out
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    use super::*;

    fn fed(bytes: &[u8]) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(10, 3), VoidListener);
        Processor::<StdSyncHandler>::new().advance(&mut term, bytes);
        term
    }

    fn cells(term: &Term<VoidListener>) -> Vec<(char, Color, Color, Flags)> {
        let top = -i32::try_from(term.history_size()).unwrap_or(0);
        (top..3)
            .flat_map(|line| (0..10).map(move |at| (line, at)))
            .map(|(line, at)| {
                let cell = &term.grid()[Line(line)][Column(at)];
                (cell.c, cell.fg, cell.bg, cell.flags)
            })
            .collect()
    }

    #[test]
    fn a_screen_replays_as_it_was_and_the_oldest_rows_go_first() {
        let source = fed("one\r\n\x1b[1;31mred\x1b[0m \x1b[48;5;100midx\x1b[0m\r\n\
             abcdefghijklm\r\n\x1b[38;2;1;2;3m漢字\x1b[0m\r\nlast\x1b[1;3H"
            .as_bytes());
        let text = serialize(&source, usize::MAX);
        let replayed = fed(text.as_bytes());
        assert_eq!(cells(&replayed), cells(&source));
        assert_eq!(replayed.grid().cursor.point, source.grid().cursor.point);

        let cut = serialize(&source, 40);
        assert!(cut.len() <= 40 && cut.contains("last") && !cut.contains("one"));
    }
}
