//! A log read by its first page and followed by pushed chunks, without its source.

use std::future::Future;
use std::rc::Rc;

use gpui::Context;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::log::{LogLine, LogLines, log_lines};

use crate::text::t;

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
    /// Whether the reader scrolled away from the newest line.
    scrolled_up: bool,
}

impl LogTail {
    /// Reads the first page: its chunks and whether older output was dropped. `select` finds this
    /// tail in the view that reads it.
    pub fn load<V: 'static>(
        page: impl Future<Output = Result<(Vec<TailChunk>, bool), String>> + 'static,
        select: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) {
        cx.spawn(async move |view, cx| {
            let page = page.await;
            view.update(cx, |view, cx| {
                select(view).loaded(page);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Takes the answer of the first page: its chunks and whether older output was dropped.
    fn loaded(&mut self, page: Result<(Vec<TailChunk>, bool), String>) {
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

    /// The wrapped view of the log, following its tail until the reader scrolls up. `select` finds
    /// this tail in the view that draws it.
    pub fn view<V: 'static>(
        &self,
        testid: &'static str,
        select: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> LogLines {
        let weak = cx.weak_entity();
        let mut log = log_lines(
            testid,
            self.lines.clone(),
            t(cx, common::NO_OUTPUT_EMPTY_HINT, &[]),
            t(cx, docker::LOGS_JUMP_TO_LATEST_LABEL, &[]),
        )
        .wrap(true)
        .follow(!self.scrolled_up)
        .on_follow_change(move |follow, _, cx| {
            weak.update(cx, |this, cx| {
                select(this).scrolled_up = !follow;
                cx.notify();
            })
            .ok();
        });
        if self.truncated {
            log = log.truncated(t(cx, common::TRUNCATED_STATUS, &[]));
        }
        if let Some(error) = &self.error {
            log = log.error(error.clone());
        }
        log
    }

    #[must_use]
    pub fn lines(&self) -> Rc<Vec<LogLine>> {
        self.lines.clone()
    }

    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }
}
