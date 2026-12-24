//! A smart run's log: the first page read, then the pushed chunks.

use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::announce::announce;
use kira_core::behaviour::log_filter::plain_text;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::log::{LogLine, log_lines};
use kira_ui::mark::mark;
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::scriptruns::{LogChunk, ReadLogArgs};

pub(crate) struct RunLog {
    lines: Rc<Vec<LogLine>>,
    last_seq: i64,
    loaded: bool,
    /// Pushed before the first page came.
    early: Vec<LogChunk>,
    truncated: bool,
    error: Option<String>,
    follow: bool,
    _push: Subscription,
}

impl RunLog {
    pub(crate) fn new(run_id: String, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let watched = run_id.clone();
        let push = hub::subscribe(w::SCRIPT_RUN_LOG_APPENDED, cx, move |push, cx| {
            let Ok(event) = push.payload else { return };
            if event.run_id != watched {
                return;
            }
            weak.update(cx, |this, cx| this.pushed(event.chunks, cx))
                .ok();
        });
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_READ_LOG,
            (ReadLogArgs {
                id: run_id,
                after_seq: 0,
            },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let read = call.wait().await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(page) => {
                        this.loaded = true;
                        this.truncated = page.truncated;
                        this.append(&page.chunks);
                        let early = std::mem::take(&mut this.early);
                        this.append(&early);
                    }
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        // Show what is pushed from here on: nothing will release it otherwise.
                        this.loaded = true;
                        let early = std::mem::take(&mut this.early);
                        this.append(&early);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            lines: Rc::default(),
            last_seq: -1,
            loaded: false,
            early: Vec::new(),
            truncated: false,
            error: None,
            follow: true,
            _push: push,
        }
    }

    fn pushed(&mut self, chunks: Vec<LogChunk>, cx: &mut Context<Self>) {
        if self.loaded {
            self.append(&chunks);
            cx.notify();
        } else {
            self.early.extend(chunks);
        }
    }

    fn append(&mut self, chunks: &[LogChunk]) {
        let lines = Rc::make_mut(&mut self.lines);
        for chunk in chunks {
            if chunk.seq <= self.last_seq {
                continue;
            }
            self.last_seq = chunk.seq;
            let id = u64::try_from(chunk.seq).unwrap_or_default();
            lines.push(LogLine::new(id, &chunk.stream, chunk.text.clone()));
        }
    }

    /// The whole log as copied text.
    fn text(&self, cx: &App) -> String {
        let mut out = Vec::with_capacity(self.lines.len() + 1);
        if self.truncated {
            out.push(t(cx, common::COPY_LOG_TRUNCATED_NOTICE, &[]));
        }
        out.extend(self.lines.iter().map(|l| plain_text(&l.text)));
        out.join("\n")
    }
}

impl Render for RunLog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut log = log_lines(
            "run-log",
            self.lines.clone(),
            t(cx, common::NO_OUTPUT_EMPTY_HINT, &[]),
            t(cx, docker::LOGS_JUMP_TO_LATEST_LABEL, &[]),
        )
        .wrap(true)
        .follow(self.follow)
        .on_follow_change(follow_into(|this: &mut Self| &mut this.follow, cx));
        if self.truncated {
            log = log.truncated(t(cx, common::TRUNCATED_STATUS, &[]));
        }
        if let Some(error) = &self.error {
            log = log.error(error.clone());
        }
        let weak = cx.weak_entity();
        let copy = action_button("run-log-copy")
            .icon("copy")
            .label(t(cx, common::ACTION_COPY_LOG_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(self.lines.is_empty())
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let text = this.text(cx);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    announce(t(cx, common::COPY_COPIED_LOG_ANNOUNCE, &[]), cx);
                })
                .ok();
            });
        mark(
            "script-run-log",
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_48()
                .child(div().flex().flex_none().justify_end().child(copy))
                .child(div().flex_1().min_h_0().child(log)),
        )
    }
}

/// A log's follow switch, kept in the flag `flag` picks.
pub(crate) fn follow_into<V: 'static>(
    flag: fn(&mut V) -> &mut bool,
    cx: &Context<V>,
) -> impl Fn(bool, &mut Window, &mut App) + 'static {
    let weak = cx.weak_entity();
    move |follow, _, cx| {
        weak.update(cx, |this, cx| {
            *flag(this) = follow;
            cx.notify();
        })
        .ok();
    }
}
