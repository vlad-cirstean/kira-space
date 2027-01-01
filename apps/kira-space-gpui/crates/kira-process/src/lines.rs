//! Splits a byte stream into lines.

/// The cap of one line; stream-json lines get large (tool results, thinking).
pub const MAX_LINE: usize = 16 << 20;

/// A line over [`MAX_LINE`] is cut, marked with `…` and delivered; the rest up to the newline is
/// dropped.
pub struct LineWriter<F: FnMut(String)> {
    buf: Vec<u8>,
    dropped: bool,
    on_line: F,
}

impl<F: FnMut(String)> LineWriter<F> {
    pub fn new(on_line: F) -> Self {
        Self {
            buf: Vec::new(),
            dropped: false,
            on_line,
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while !rest.is_empty() {
            let Some(end) = rest.iter().position(|byte| *byte == b'\n') else {
                self.accumulate(rest);
                return;
            };
            self.accumulate(&rest[..end]);
            self.emit();
            rest = &rest[end + 1..];
        }
    }

    /// Delivers a last line without a newline.
    pub fn flush(&mut self) {
        if !self.buf.is_empty() {
            self.emit();
        }
    }

    fn accumulate(&mut self, bytes: &[u8]) {
        if self.dropped {
            return;
        }
        let room = MAX_LINE - self.buf.len();
        if bytes.len() > room {
            self.buf.extend_from_slice(&bytes[..room]);
            self.dropped = true;
            return;
        }
        self.buf.extend_from_slice(bytes);
    }

    fn emit(&mut self) {
        let mut line = String::from_utf8_lossy(&self.buf).into_owned();
        if self.dropped {
            line.push('…');
        }
        self.buf.clear();
        self.dropped = false;
        (self.on_line)(line);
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
