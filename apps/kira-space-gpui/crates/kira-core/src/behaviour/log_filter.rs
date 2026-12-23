//! The one log find model: a trimmed, case-insensitive filter that ignores ANSI styling.

/// The text of a log line without ANSI escape sequences.
pub fn plain_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final byte 0x40..=0x7e.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to BEL or ESC \.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[derive(Default)]
pub struct LogFilter {
    filter: String,
}

impl LogFilter {
    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
    }

    fn needle(&self) -> String {
        self.filter.trim().to_lowercase()
    }

    /// The lines that hold the filter, all of them when it is empty.
    pub fn shown<'a, T>(&self, lines: &'a [T], text: impl Fn(&T) -> &str) -> Vec<&'a T> {
        let needle = self.needle();
        lines
            .iter()
            .filter(|line| {
                needle.is_empty() || plain_text(text(line)).to_lowercase().contains(&needle)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{LogFilter, plain_text};

    #[test]
    fn plain_text_drops_escapes() {
        assert_eq!(plain_text("\u{1b}[31mred\u{1b}[0m plain"), "red plain");
        assert_eq!(plain_text("\u{1b}]0;title\u{7}after"), "after");
        assert_eq!(plain_text("no escapes"), "no escapes");
    }

    #[test]
    fn filter_is_trimmed_case_blind_and_ansi_blind() {
        let lines = ["\u{1b}[1mERROR\u{1b}[0m disk full", "ok", "Error again"];
        let mut filter = LogFilter::default();
        assert_eq!(filter.shown(&lines, |l| l).len(), 3);
        filter.set("  error ");
        assert_eq!(filter.shown(&lines, |l| l), [&lines[0], &lines[2]]);
        filter.set("rror d");
        assert_eq!(filter.shown(&lines, |l| l), [&lines[0]]);
    }
}
