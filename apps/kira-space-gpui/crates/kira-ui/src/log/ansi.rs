//! SGR escapes of one log line as styled segments, and the severity a line states.

/// A colour an escape names: the 16 palette entries, or a literal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnsiColour {
    /// 0 to 7 normal, 8 to 15 bright.
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AnsiSegment {
    pub text: String,
    pub fg: Option<AnsiColour>,
    pub bg: Option<AnsiColour>,
    pub bold: bool,
    pub faint: bool,
}

#[derive(Clone, Copy, Default)]
struct Style {
    fg: Option<AnsiColour>,
    bg: Option<AnsiColour>,
    bold: bool,
    faint: bool,
}

fn xterm(n: u8) -> AnsiColour {
    match n {
        0..=15 => AnsiColour::Palette(n),
        16..=231 => {
            let level = |c: u8| if c == 0 { 0 } else { 55 + 40 * c };
            let n = n - 16;
            AnsiColour::Rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        _ => {
            let grey = 8 + 10 * (n - 232);
            AnsiColour::Rgb(grey, grey, grey)
        }
    }
}

/// Reads an extended colour (`5;n` or `2;r;g;b`) from `params` at `at`; returns it and the count
/// of parameters used after the introducer.
fn extended(params: &[u16], at: usize) -> Option<(AnsiColour, usize)> {
    let channel = |i: usize| u8::try_from(*params.get(at + i)?).ok();
    match params.get(at)? {
        5 => Some((xterm(channel(1)?), 2)),
        2 => Some((AnsiColour::Rgb(channel(1)?, channel(2)?, channel(3)?), 4)),
        _ => None,
    }
}

/// The colon form of an extended colour, one parameter with its parts: `38:5:n`, `38:2:r:g:b` or
/// `38:2:space:r:g:b`.
fn joined(parts: &[u16]) -> Option<AnsiColour> {
    let channel = |v: &u16| u8::try_from(*v).ok();
    match parts {
        [_, 5, n, ..] => Some(xterm(channel(n)?)),
        [_, 2, .., r, g, b] => Some(AnsiColour::Rgb(channel(r)?, channel(g)?, channel(b)?)),
        _ => None,
    }
}

fn apply(style: &mut Style, params: &vte::Params) {
    let groups: Vec<&[u16]> = params.iter().collect();
    let first: Vec<u16> = groups.iter().map(|g| g[0]).collect();
    let mut i = 0;
    while i < groups.len() {
        let (code, parts) = (first[i], groups[i]);
        i += 1;
        match code {
            0 => *style = Style::default(),
            1 => style.bold = true,
            2 => style.faint = true,
            22 => {
                style.bold = false;
                style.faint = false;
            }
            30..=37 => style.fg = Some(AnsiColour::Palette((code - 30) as u8)),
            90..=97 => style.fg = Some(AnsiColour::Palette((code - 90 + 8) as u8)),
            40..=47 => style.bg = Some(AnsiColour::Palette((code - 40) as u8)),
            100..=107 => style.bg = Some(AnsiColour::Palette((code - 100 + 8) as u8)),
            39 => style.fg = None,
            49 => style.bg = None,
            38 | 48 => {
                let colour = if parts.len() > 1 {
                    joined(parts)
                } else {
                    extended(&first, i).map(|(colour, used)| {
                        i += used;
                        colour
                    })
                };
                if let Some(colour) = colour {
                    if code == 38 {
                        style.fg = Some(colour);
                    } else {
                        style.bg = Some(colour);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Segments {
    out: Vec<AnsiSegment>,
    style: Style,
    text: String,
}

impl Segments {
    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.out.push(AnsiSegment {
                text: std::mem::take(&mut self.text),
                fg: self.style.fg,
                bg: self.style.bg,
                bold: self.style.bold,
                faint: self.style.faint,
            });
        }
    }
}

impl vte::Perform for Segments {
    fn print(&mut self, c: char) {
        self.text.push(c);
    }

    fn execute(&mut self, byte: u8) {
        if byte == b'\t' {
            self.text.push('\t');
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, marks: &[u8], _: bool, action: char) {
        if action == 'm' && marks.is_empty() {
            self.flush();
            apply(&mut self.style, params);
        }
    }
}

/// Splits `line` at its SGR escapes. Every other escape sequence and control byte but the tab is
/// dropped.
pub fn parse_ansi(line: &str) -> Vec<AnsiSegment> {
    let mut segments = Segments::default();
    vte::Parser::new().advance(&mut segments, line.as_bytes());
    segments.flush();
    segments.out
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LogLevel {
    Error,
    Warn,
}

fn has_word(text: &str, words: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    words.iter().any(|word| {
        lower.match_indices(word).any(|(at, _)| {
            let before = at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_';
            let end = at + word.len();
            let after =
                end >= bytes.len() || !bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_';
            before && after
        })
    })
}

/// klog prefix `E0522`: the letter then four digits, on a word boundary.
fn has_klog(text: &str, letter: u8) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(5).enumerate().any(|(at, w)| {
        w[0] == letter
            && w[1..].iter().all(u8::is_ascii_digit)
            && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_')
            && bytes
                .get(at + 5)
                .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
    })
}

/// The severity a line states, error first.
pub fn log_level_of(text: &str) -> Option<LogLevel> {
    if has_word(text, &["error", "fatal", "panic"])
        || text.to_ascii_lowercase().contains("level=error")
        || has_klog(text, b'E')
    {
        Some(LogLevel::Error)
    } else if has_word(text, &["warn", "warning"])
        || text.to_ascii_lowercase().contains("level=warn")
        || has_klog(text, b'W')
    {
        Some(LogLevel::Warn)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_bold_and_reset_split_the_line() {
        let segments = parse_ansi("a\u{1b}[1;31mred\u{1b}[0m b\u{1b}[38;2;1;2;3mc\u{1b}[K");
        let shape: Vec<_> = segments
            .iter()
            .map(|s| (s.text.as_str(), s.fg, s.bold))
            .collect();
        assert_eq!(
            shape,
            [
                ("a", None, false),
                ("red", Some(AnsiColour::Palette(1)), true),
                (" b", None, false),
                ("c", Some(AnsiColour::Rgb(1, 2, 3)), false),
            ]
        );
    }

    #[test]
    fn other_escapes_drop_and_colon_colours_resolve() {
        let s = parse_ansi("\u{1b}]8;;http://x\u{1b}\\link\u{1b}]8;;\u{7}\u{1b}]0;title\u{7}!");
        assert_eq!(
            s.iter().map(|s| s.text.as_str()).collect::<String>(),
            "link!"
        );
        let s = parse_ansi("\u{1b}[1m\u{1b}[38:2::1:2:3mx\u{1b}[48:5:196my");
        assert_eq!(s[0].fg, Some(AnsiColour::Rgb(1, 2, 3)));
        assert!(s[0].bold);
        assert_eq!(s[1].bg, Some(AnsiColour::Rgb(255, 0, 0)));
    }

    #[test]
    fn extended_and_bright_colours_resolve() {
        let s = parse_ansi("\u{1b}[48;5;196;92mx");
        assert_eq!(s[0].bg, Some(AnsiColour::Rgb(255, 0, 0)));
        assert_eq!(s[0].fg, Some(AnsiColour::Palette(10)));
        assert_eq!(parse_ansi("plain")[0].text, "plain");
    }

    #[test]
    fn levels_need_a_word_and_error_wins() {
        assert_eq!(log_level_of("a fatal thing"), Some(LogLevel::Error));
        assert_eq!(log_level_of("no errors here"), None);
        assert_eq!(log_level_of("E0522 12:00 boom"), Some(LogLevel::Error));
        assert_eq!(log_level_of("level=warn x"), Some(LogLevel::Warn));
        assert_eq!(log_level_of("warn and error"), Some(LogLevel::Error));
        assert_eq!(log_level_of("e0522 lower"), None);
    }
}
