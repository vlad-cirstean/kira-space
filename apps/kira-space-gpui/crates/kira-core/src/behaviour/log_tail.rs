//! A log read by its first page and followed by pushed chunks, without its source.

use std::future::Future;
use std::rc::Rc;

use gpui::{App, Context, Subscription};
use kira_i18n::messages::catalog::{common, docker};
use kira_query::hub;
use kira_ui::log::{LogLine, LogLines, log_lines};
use kira_wire::Channel;
use serde::de::DeserializeOwned;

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
}

impl LogTail {
    /// Follows a log: reads its first page (its chunks and whether older output was dropped) and
    /// takes what `channel` pushes until the subscription drops. `take` gives the chunks of an
    /// event of this log, `select` finds this tail in the view that reads it.
    pub fn follow<V: 'static, E: DeserializeOwned + 'static>(
        channel: Channel<E>,
        take: impl Fn(E) -> Option<Vec<TailChunk>> + 'static,
        page: impl Future<Output = Result<(Vec<TailChunk>, bool), String>> + 'static,
        select: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> Subscription {
        let view = cx.weak_entity();
        let push = hub::subscribe(channel, cx, move |push, cx| {
            let Some(chunks) = push.payload.ok().and_then(&take) else {
                return;
            };
            view.update(cx, |view, cx| {
                if select(view).pushed(chunks) {
                    cx.notify();
                }
            })
            .ok();
        });
        cx.spawn(async move |view, cx| {
            let page = page.await;
            view.update(cx, |view, cx| {
                select(view).loaded(page);
                cx.notify();
            })
            .ok();
        })
        .detach();
        push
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

    /// The wrapped view of the log: it opens at its start and follows the tail while the reader
    /// is there.
    pub fn view(&self, testid: &'static str, cx: &App) -> LogLines {
        let mut log = log_lines(
            testid,
            self.lines.clone(),
            t(cx, common::NO_OUTPUT_EMPTY_HINT, &[]),
            t(cx, docker::LOGS_JUMP_TO_LATEST_LABEL, &[]),
        )
        .wrap(true);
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
