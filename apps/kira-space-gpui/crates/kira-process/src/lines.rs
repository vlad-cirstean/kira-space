//! Splits a byte stream into lines.

/// The cap of one line; stream-json lines get large (tool results, thinking).
pub const MAX_LINE: usize = 16 << 20;

/// A partial line, capped. A line over the cap is cut and given at once; the rest up to its newline
/// is dropped.
pub struct Lines {
    buf: Vec<u8>,
    skipping: bool,
    cap: usize,
}

impl Lines {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: Vec::new(),
            skipping: false,
            cap,
        }
    }

    /// Gives `on_line` each line `bytes` completes, without its newline, and whether it was cut.
    pub fn write(&mut self, bytes: &[u8], mut on_line: impl FnMut(&[u8], bool)) {
        let mut rest = bytes;
        while !rest.is_empty() {
            let newline = rest.iter().position(|byte| *byte == b'\n');
            let head = &rest[..newline.unwrap_or(rest.len())];
            if !self.skipping {
                let room = self.cap - self.buf.len();
                self.buf.extend_from_slice(&head[..head.len().min(room)]);
                if head.len() > room {
                    on_line(&self.buf, true);
                    self.buf = Vec::new();
                    self.skipping = true;
                }
            }
            let Some(newline) = newline else {
                return;
            };
            if self.skipping {
                self.skipping = false;
            } else {
                on_line(&self.buf, false);
                self.buf.clear();
            }
            rest = &rest[newline + 1..];
        }
    }

    /// Gives a last line without a newline.
    pub fn flush(&mut self, mut on_line: impl FnMut(&[u8], bool)) {
        if !self.buf.is_empty() {
            on_line(&self.buf, false);
            self.buf.clear();
        }
    }
}

fn text(line: &[u8], cut: bool) -> String {
    let mut text = String::from_utf8_lossy(line).into_owned();
    if cut {
        text.push('…');
    }
    text
}

/// [`Lines`] of [`MAX_LINE`] as text, a cut one marked with `…`.
pub struct LineWriter<F: FnMut(String)> {
    lines: Lines,
    on_line: F,
}

impl<F: FnMut(String)> LineWriter<F> {
    pub fn new(on_line: F) -> Self {
        Self {
            lines: Lines::new(MAX_LINE),
            on_line,
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        let on_line = &mut self.on_line;
        self.lines
            .write(bytes, |line, cut| on_line(text(line, cut)));
    }

    /// Delivers a last line without a newline.
    pub fn flush(&mut self) {
        let on_line = &mut self.on_line;
        self.lines.flush(|line, cut| on_line(text(line, cut)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_a_long_line() {
        let mut got = Vec::new();
        let mut writer = LineWriter::new(|line| got.push(line));
        let chunk = vec![b'x'; 1 << 20];
        for _ in 0..(MAX_LINE >> 20) + 2 {
            writer.write(&chunk);
        }
        writer.write(b"\nnext\n");
        assert_eq!(got.len(), 2);
        assert_eq!(got[1], "next");
        assert!(got[0].ends_with('…') && got[0].len() <= MAX_LINE + 4);
    }
}
