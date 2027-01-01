//! Output of a process as plain text: no escape sequence, no control byte but the tab.

use std::sync::Mutex;

use kira_base::sync::lock;

struct Plain(String);

impl vte::Perform for Plain {
    fn print(&mut self, c: char) {
        // `vte` counts DEL as printable.
        if c != '\u{7f}' {
            self.0.push(c);
        }
    }

    fn execute(&mut self, byte: u8) {
        // From 0x80 up it is a C1 character of the text, not a byte of its own.
        if byte == b'\t' || byte >= 0x80 {
            self.0.push(char::from(byte));
        }
    }
}

/// One line without its escape sequences, an unfinished one with all that follows it. Bytes that
/// are no UTF-8 become U+FFFD.
pub fn sanitize_line(raw: &[u8]) -> String {
    let mut plain = Plain(String::with_capacity(raw.len()));
    // Decoded first: `vte` takes a lone byte of 0x80 to 0x9F for a control, not for bad text.
    vte::Parser::new().advance(&mut plain, String::from_utf8_lossy(raw).as_bytes());
    plain.0
}

#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    /// Older bytes were dropped, so the first line may be a part of one.
    cut: bool,
}

/// The last bytes of a process's output, for its final lines.
pub struct Tail {
    max: usize,
    kept: Mutex<Kept>,
}

impl Tail {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            kept: Mutex::default(),
        }
    }

    /// Appends `bytes` and drops the oldest over the cap.
    pub fn write(&self, bytes: &[u8]) {
        let mut kept = lock(&self.kept);
        kept.bytes.extend_from_slice(bytes);
        if let Some(over @ 1..) = kept.bytes.len().checked_sub(self.max) {
            kept.bytes.drain(..over);
            kept.cut = true;
        }
    }

    /// The last `count` lines that hold text, trimmed and joined by newlines. Of a line that a
    /// carriage return draws again, only the last drawing counts.
    pub fn lines(&self, count: usize) -> String {
        let kept = lock(&self.kept);
        let mut parts = kept.bytes.split(|byte| *byte == b'\n');
        if kept.cut && kept.bytes.contains(&b'\n') {
            parts.next();
        }
        let mut lines: Vec<String> = parts
            .rev()
            .filter_map(|part| {
                let end = part.iter().rposition(|byte| *byte != b'\r');
                let part = &part[..end.map_or(0, |at| at + 1)];
                let drawn = part.rsplit(|byte| *byte == b'\r').next().unwrap_or(part);
                let line = sanitize_line(drawn);
                let line = line.trim();
                (!line.is_empty()).then(|| line.to_owned())
            })
            .take(count)
            .collect();
        lines.reverse();
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(max: usize, writes: &[&str]) -> Tail {
        let tail = Tail::new(max);
        for write in writes {
            tail.write(write.as_bytes());
        }
        tail
    }

    #[test]
    fn bytes_that_are_no_utf8_become_the_replacement_char() {
        assert_eq!(
            sanitize_line(b"hello \xff\xfe world"),
            "hello \u{fffd}\u{fffd} world"
        );
        assert_eq!(sanitize_line(b"a\x85b"), "a\u{fffd}b");
    }

    #[test]
    fn control_bytes_but_the_tab_are_dropped() {
        assert_eq!(sanitize_line(b"a\x01b\x07c\td\x1fe"), "abc\tde");
    }

    #[test]
    fn del_is_dropped() {
        assert_eq!(sanitize_line(b"a\x7fb"), "ab");
    }

    #[test]
    fn csi_is_stripped() {
        assert_eq!(sanitize_line(b"\x1b[31mred\x1b[0m plain"), "red plain");
    }

    #[test]
    fn osc_is_stripped_with_either_terminator() {
        let raw = b"before\x1b]0;window title\x07after\x1b]8;;http://x\x1b\\end";
        assert_eq!(sanitize_line(raw), "beforeafterend");
    }

    #[test]
    fn an_unfinished_escape_is_dropped() {
        assert_eq!(sanitize_line(b"keep\x1b[31"), "keep");
    }

    #[test]
    fn plain_text_passes_unchanged() {
        let line = "installing deps... done (1/1)";
        assert_eq!(sanitize_line(line.as_bytes()), line);
    }

    #[test]
    fn an_escape_split_across_writes_is_stripped() {
        let tail = tail(1024, &["\x1b[3", "1mboom\x1b[0m\r\n"]);
        assert_eq!(tail.lines(10), "boom");
    }

    #[test]
    fn a_carriage_return_keeps_the_last_drawing() {
        let tail = tail(1024, &["10%\r50%\r100%\ndone\n"]);
        assert_eq!(tail.lines(10), "100%\ndone");
    }

    #[test]
    fn the_line_cap_keeps_the_end() {
        let tail = tail(1024, &["a\nb\n\nc\nd\n"]);
        assert_eq!(tail.lines(2), "c\nd");
    }

    #[test]
    fn the_byte_cap_drops_the_part_line_in_front() {
        let tail = tail(16, &["héllo wörld line\nsecond\nthird\n"]);
        assert_eq!(tail.lines(10), "second\nthird");
    }

    #[test]
    fn a_last_line_without_a_newline_is_kept() {
        let tail = tail(1024, &["one\ntwo"]);
        assert_eq!(tail.lines(10), "one\ntwo");
    }
}
