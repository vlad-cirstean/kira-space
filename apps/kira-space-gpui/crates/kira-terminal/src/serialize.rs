//! A screen written out as text and SGR escapes, so another window's terminal replays it: the
//! scrollback and screen rows, the colours and attributes, and the cursor's place.

use std::fmt::Write as _;

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, Processor, StdSyncHandler};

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

/// Modes a running program set, with the sequence that sets each on a fresh terminal. The order is
/// the web serializer's; the mouse encodings are added, which it leaves out.
const MODES: [(TermMode, &str); 11] = [
    (TermMode::APP_CURSOR, "\x1b[?1h"),
    (TermMode::APP_KEYPAD, "\x1b="),
    (TermMode::BRACKETED_PASTE, "\x1b[?2004h"),
    (TermMode::INSERT, "\x1b[4h"),
    (TermMode::ORIGIN, "\x1b[?6h"),
    (TermMode::FOCUS_IN_OUT, "\x1b[?1004h"),
    (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"),
    (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
    (TermMode::MOUSE_MOTION, "\x1b[?1003h"),
    (TermMode::SGR_MOUSE, "\x1b[?1006h"),
    (TermMode::UTF8_MOUSE, "\x1b[?1005h"),
];

/// Modes on by default, with the sequence that clears each.
const CLEARED: [(TermMode, &str); 3] = [
    (TermMode::LINE_WRAP, "\x1b[?7l"),
    (TermMode::ALTERNATE_SCROLL, "\x1b[?1007l"),
    (TermMode::SHOW_CURSOR, "\x1b[?25l"),
];

fn modes(mode: TermMode) -> String {
    let set = MODES.iter().filter(|(flag, _)| mode.contains(*flag));
    let cleared = CLEARED.iter().filter(|(flag, _)| !mode.contains(*flag));
    set.chain(cleared).map(|(_, sequence)| *sequence).collect()
}

fn place<T>(term: &Term<T>) -> String {
    let cursor = term.grid().cursor.point;
    format!("\x1b[{};{}H", cursor.line.0 + 1, cursor.column.0 + 1)
}

/// The last `count` lines of the screen and its history as plain text, trailing blank ones left out.
pub(crate) fn tail<T>(term: &Term<T>, count: usize) -> String {
    let top = -i32::try_from(term.history_size()).unwrap_or(i32::MAX);
    let bottom = i32::try_from(term.screen_lines()).unwrap_or(i32::MAX) - 1;
    let mut lines = Vec::new();
    for line in (top..=bottom).rev() {
        let cells = &term.grid()[Line(line)];
        let text: String = (0..term.columns())
            .map(|at| &cells[Column(at)])
            .filter(|cell| {
                !cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            })
            .map(|cell| cell.c)
            .collect();
        let text = text.trim_end();
        if lines.is_empty() && text.is_empty() {
            continue;
        }
        lines.push(text.to_owned());
        if lines.len() == count {
            break;
        }
    }
    lines.reverse();
    lines.join("\n")
}

/// The newest rows of the active screen and its history that fit `left`.
fn rows<T>(term: &Term<T>, left: usize) -> String {
    let top = -i32::try_from(term.history_size()).unwrap_or(i32::MAX);
    let bottom = i32::try_from(term.screen_lines()).unwrap_or(i32::MAX) - 1;
    let mut left = left;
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
    rows.concat()
}

/// The alternate screen, row by row at its place: a full screen program's scroll region must not
/// move what is written.
fn alternate<T>(term: &Term<T>) -> String {
    let mut out = String::new();
    for line in 0..i32::try_from(term.screen_lines()).unwrap_or(i32::MAX) {
        let (text, _) = row(term, Line(line));
        if !text.is_empty() {
            write!(out, "\x1b[{};1H{text}", line + 1).ok();
        }
    }
    out
}

/// The newest rows that fit `max_bytes`, then the modes and the cursor's place. With the alternate
/// screen up both screens go, so leaving it in the other window shows the shell again.
pub(crate) fn serialize<T: EventListener>(term: &mut Term<T>, max_bytes: usize) -> String {
    let mode = *term.mode();
    let tail = modes(mode) + &place(term);
    if !mode.contains(TermMode::ALT_SCREEN) {
        return rows(term, max_bytes.saturating_sub(tail.len())) + &tail;
    }
    let upper = alternate(term);
    let cursor = place(term);
    // Only the active screen can be read. Swapping back empties the alternate one, so it is
    // written there again.
    term.swap_alt();
    let enter = format!("{}\x1b[?1049h\x1b[H", place(term));
    let left = max_bytes.saturating_sub(tail.len() + enter.len() + upper.len());
    let lower = rows(term, left);
    term.swap_alt();
    // Rows are placed from the screen's top, not the scroll region's.
    let (off, on) = if mode.contains(TermMode::ORIGIN) {
        ("\x1b[?6l", "\x1b[?6h")
    } else {
        ("", "")
    };
    let restore = format!("{off}{upper}{on}{cursor}");
    Processor::<StdSyncHandler>::new().advance(term, restore.as_bytes());
    lower + &enter + &upper + &tail
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;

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
        let mut source = fed("one\r\n\x1b[1;31mred\x1b[0m \x1b[48;5;100midx\x1b[0m\r\n\
             abcdefghijklm\r\n\x1b[38;2;1;2;3m漢字\x1b[0m\r\nlast\x1b[1;3H"
            .as_bytes());
        let text = serialize(&mut source, usize::MAX);
        let replayed = fed(text.as_bytes());
        assert_eq!(cells(&replayed), cells(&source));
        assert_eq!(replayed.grid().cursor.point, source.grid().cursor.point);

        let cut = serialize(&mut source, 40);
        assert!(cut.len() <= 40 && cut.contains("last") && !cut.contains("one"));
    }

    #[test]
    fn a_full_screen_program_keeps_its_modes_and_the_shell_under_it() {
        let mut source = fed(
            b"$ vim\r\n\x1b[?2004h\x1b[?1h\x1b=\x1b[?1049h\x1b[1;1Hbuffer\x1b[?1002h\x1b[?1006h\
              \x1b[?1004h\x1b[?25l\x1b[3;4H",
        );
        let shown = (cells(&source), *source.mode(), source.grid().cursor.point);
        let text = serialize(&mut source, usize::MAX);
        assert_eq!(
            (cells(&source), *source.mode(), source.grid().cursor.point),
            shown
        );
        let mut replayed = fed(text.as_bytes());
        assert_eq!(cells(&replayed), shown.0);
        assert_eq!(
            (*replayed.mode(), replayed.grid().cursor.point),
            (shown.1, shown.2)
        );
        Processor::<StdSyncHandler>::new().advance(&mut replayed, b"\x1b[?1049l");
        Processor::<StdSyncHandler>::new().advance(&mut source, b"\x1b[?1049l");
        assert_eq!(cells(&replayed), cells(&source));
        assert_eq!(replayed.grid().cursor.point, source.grid().cursor.point);
    }
}
