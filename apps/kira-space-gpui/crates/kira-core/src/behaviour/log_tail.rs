//! A log read by its first page and followed by pushed chunks, without its source.

use std::rc::Rc;

use kira_ui::log::LogLine;

/// One chunk of a log as any source sends it.
#[derive(Clone, Debug)]
pub struct TailChunk {
    pub seq: i64,
    pub stream: String,
    pub text: String,
}

#[derive(Default)]
pub struct LogTail {
    lines: Rc<Vec<LogLine>>,
    last_seq: Option<i64>,
    loaded: bool,
    /// Pushed before the first page came.
    early: Vec<TailChunk>,
    truncated: bool,
    error: Option<String>,
}

impl LogTail {
    /// Takes the answer of the first page: its chunks and whether older output was dropped.
    pub fn loaded(&mut self, page: Result<(Vec<TailChunk>, bool), String>) {
        match page {
            Ok((chunks, truncated)) => {
                self.loaded = true;
                self.truncated = truncated;
                self.append(&chunks);
                let early = std::mem::take(&mut self.early);
                self.append(&early);
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Whether the lines changed: a push before the first page waits for it.
    pub fn pushed(&mut self, chunks: Vec<TailChunk>) -> bool {
        if self.loaded {
            self.append(&chunks);
            true
        } else {
            self.early.extend(chunks);
            false
        }
    }

    fn append(&mut self, chunks: &[TailChunk]) {
        let lines = Rc::make_mut(&mut self.lines);
        for chunk in chunks {
            if self.last_seq.is_some_and(|last| chunk.seq <= last) {
                continue;
            }
            self.last_seq = Some(chunk.seq);
            let id = u64::try_from(chunk.seq).unwrap_or_default();
            lines.push(LogLine::new(id, &chunk.stream, chunk.text.clone()));
        }
    }

    #[must_use]
    pub fn lines(&self) -> Rc<Vec<LogLine>> {
        self.lines.clone()
    }

    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}
