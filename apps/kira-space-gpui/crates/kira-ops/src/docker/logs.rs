//! A container's live log: the stream it opens, the lines it keeps and the toolbar over them.

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::log_filter::{LogFilter, plain_text};
use kira_core::ids::new_uuid;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, search_field, toggle_button, toggle_group,
};
use kira_ui::log::{LogLine, log_lines};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::docker::{LogsEvent, LogsOpenArgs, StreamArgs};

use super::store::{Docker, send};
use crate::automations::run_log::follow_into;

/// Lines the view keeps; older ones drop off the top.
const MAX_LINES: usize = 20_000;
/// Tail sizes on offer; -1 is every line.
const TAILS: [i64; 4] = [100, 1000, 5000, -1];
const REOPEN_DELAY: Duration = Duration::from_millis(150);

pub(super) struct LogsView {
    store: Entity<Docker>,
    container_id: String,
    stream_id: String,
    opening: Option<Task<()>>,
    reopen: Debounce<Self>,
    lines: Vec<LogLine>,
    shown: Rc<Vec<LogLine>>,
    filter: LogFilter,
    input: Entity<InputState>,
    seq: u64,
    tail: i64,
    follow: bool,
    timestamps: bool,
    wrap: bool,
    ended: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

/// A 192 px input, as the web's, after the field's search glyph.
const SEARCH_W: f32 = 235.0;

impl LogsView {
    pub(super) fn new(
        store: Entity<Docker>,
        container_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = store
            .read(cx)
            .log_filters
            .get(&container_id)
            .cloned()
            .unwrap_or_default();
        let placeholder = t(cx, common::LOGS_FILTER_PLACEHOLDER, &[]);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(filter.clone())
        });
        let weak = cx.weak_entity();
        let events = hub::subscribe(w::DOCKER_LOGS, cx, move |push, cx| {
            let Ok(event) = push.payload else { return };
            weak.update(cx, |this, cx| this.received(event, cx)).ok();
        });
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let value = input.read(cx).value().to_string();
                this.store.update(cx, |s, _| {
                    s.log_filters
                        .insert(this.container_id.clone(), value.clone());
                });
                this.filter.set(value);
                this.refilter();
                cx.notify();
            }
        });
        // The stream ended with its backend, and nothing says so.
        let weak = cx.weak_entity();
        let restarted = hub::on_restart(cx, move |cx| {
            weak.update(cx, Self::schedule_open).ok();
        });
        cx.on_release(Self::close).detach();
        let mut find = LogFilter::default();
        find.set(filter);
        let mut this = Self {
            store,
            container_id,
            stream_id: String::new(),
            opening: None,
            reopen: Debounce::new(REOPEN_DELAY),
            lines: Vec::new(),
            shown: Rc::default(),
            filter: find,
            input,
            seq: 0,
            tail: 1000,
            follow: true,
            timestamps: false,
            wrap: false,
            ended: false,
            error: None,
            _subscriptions: vec![events, typed, restarted],
        };
        this.schedule_open(cx);
        this
    }

    fn schedule_open(&mut self, cx: &mut Context<Self>) {
        self.reopen.call(cx, |this, cx| this.open(cx));
    }

    /// Closes the stream once its open has landed: a close that overtakes it would find nothing.
    fn close(&mut self, cx: &mut App) {
        let stream_id = std::mem::take(&mut self.stream_id);
        let Some(opening) = self.opening.take() else {
            return;
        };
        cx.spawn(async move |cx| {
            opening.await;
            cx.update(|cx| {
                send(
                    b::DOCKER_SERVICE_LOGS_CLOSE,
                    (StreamArgs { stream_id },),
                    cx,
                );
            });
        })
        .detach();
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.close(cx);
        self.lines.clear();
        self.refilter();
        self.ended = false;
        self.error = None;
        self.stream_id = format!("docker-logs:{}", new_uuid());
        let args = LogsOpenArgs {
            window_key: self.store.read(cx).window_key.clone(),
            stream_id: self.stream_id.clone(),
            container_id: self.container_id.clone(),
            tail: self.tail,
            timestamps: self.timestamps,
            follow: true,
        };
        let call = client::call(b::DOCKER_SERVICE_LOGS_OPEN, (args,), cx);
        let stream_id = self.stream_id.clone();
        self.opening = Some(cx.spawn(async move |this, cx| {
            let Err(error) = call.wait().await else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.stream_id == stream_id {
                    this.error = Some(error_text(&error));
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn received(&mut self, event: LogsEvent, cx: &mut Context<Self>) {
        if event.stream_id != self.stream_id {
            return;
        }
        if !event.lines.is_empty() {
            let from = self.lines.len();
            for line in event.lines {
                let mut next = LogLine::new(self.seq, &line.stream, line.text);
                next.ts = (!line.ts.is_empty()).then(|| SharedString::from(line.ts));
                self.seq += 1;
                self.lines.push(next);
            }
            self.append(from);
        }
        if event.ended {
            self.ended = true;
            if !event.error.is_empty() {
                self.error = Some(event.error);
            }
        }
        cx.notify();
    }

    fn refilter(&mut self) {
        self.shown = Rc::new(self.matching(&self.lines));
    }

    /// The lines the filter keeps; without one, no line is read.
    fn matching(&self, lines: &[LogLine]) -> Vec<LogLine> {
        if self.filter.filter().trim().is_empty() {
            return lines.to_vec();
        }
        let kept = self.filter.shown(lines, |line| &line.text);
        kept.into_iter().cloned().collect()
    }

    /// Takes in the lines from `from` on, and drops what fell off the top.
    fn append(&mut self, from: usize) {
        let fresh = self.matching(&self.lines[from..]);
        let over = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..over);
        let shown = Rc::make_mut(&mut self.shown);
        shown.extend(fresh);
        if let Some(first) = self.lines.first().map(|l| l.id) {
            let gone = shown.partition_point(|l| l.id < first);
            shown.drain(..gone);
        }
    }

    fn toggle(
        &self,
        testid: &'static str,
        label: String,
        on: bool,
        flip: fn(&mut Self, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let spec = ToggleSpec {
            testid: testid.into(),
            label: label.into(),
            glyph: None,
            pressed: on,
            variant: ToggleVariant::Default,
            size: ToggleSize::Kira,
            on_press: Some(Rc::new(move |_, cx| {
                weak.update(cx, flip).ok();
            })),
        };
        toggle_button(spec, window, cx).into_any_element()
    }

    fn toolbar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let follow = self.toggle(
            "docker-logs-follow",
            t(cx, common::LOGS_FOLLOW_LABEL, &[]),
            self.follow,
            |this, cx| {
                this.follow = !this.follow;
                cx.notify();
            },
            window,
            cx,
        );
        let timestamps = self.toggle(
            "docker-logs-timestamps",
            t(cx, common::LOGS_TIMESTAMPS_LABEL, &[]),
            self.timestamps,
            |this, cx| {
                this.timestamps = !this.timestamps;
                this.schedule_open(cx);
                cx.notify();
            },
            window,
            cx,
        );
        let wrap = self.toggle(
            "docker-logs-wrap",
            t(cx, common::LOGS_WRAP_LABEL, &[]),
            self.wrap,
            |this, cx| {
                this.wrap = !this.wrap;
                cx.notify();
            },
            window,
            cx,
        );
        let tails = TAILS
            .iter()
            .map(|&n| ToggleItem {
                value: n.to_string().into(),
                label: if n < 0 {
                    t(cx, common::STATE_ALL_OPTION, &[])
                } else {
                    t(cx, common::LOGS_TAIL_OPTION, &[("count", n.into())])
                }
                .into(),
                icon: None,
            })
            .collect();
        let weak = cx.weak_entity();
        let tail = toggle_group(
            "docker-logs-tail",
            tails,
            vec![self.tail.to_string().into()],
        )
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::Kira)
        .on_change(move |values, _, cx| {
            let Some(tail) = values.first().and_then(|v| v.parse().ok()) else {
                return;
            };
            weak.update(cx, |this, cx| {
                this.tail = tail;
                this.schedule_open(cx);
                cx.notify();
            })
            .ok();
        });
        let shown = self.shown.clone();
        let copy = action_button("docker-logs-copy")
            .icon("copy")
            .label(t(cx, common::ACTION_COPY_LOG_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .disabled(shown.is_empty())
            .on_press(move |_, cx| {
                let lines: Vec<String> = shown.iter().map(|l| plain_text(&l.text)).collect();
                cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
            });
        let weak = cx.weak_entity();
        let clear = action_button("docker-logs-clear")
            .icon("clear-all")
            .label(t(cx, common::ACTION_CLEAR_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    this.lines.clear();
                    this.refilter();
                    cx.notify();
                })
                .ok();
            });
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .min_h(px(lengths::BAR_H))
            .gap(px(lengths::S_3))
            .px(px(lengths::S_4))
            .py(px(lengths::S_2))
            .child(follow)
            .child(timestamps)
            .child(wrap)
            .child(tail)
            .child(div().w(px(SEARCH_W)).child(search_field(
                "docker-logs-filter",
                &self.input,
                t(cx, common::LOGS_FILTER_PLACEHOLDER, &[]),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )))
            .child(copy)
            .child(clear)
            .into_any_element()
    }

    fn footer(&self, cx: &App) -> Option<AnyElement> {
        let status = (!self.filter.filter().trim().is_empty()).then(|| {
            t(
                cx,
                common::LOGS_MATCHES_STATUS,
                &[
                    ("shown", self.shown.len().into()),
                    ("total", self.lines.len().into()),
                ],
            )
        });
        let stopped = self.ended && self.error.is_none();
        (status.is_some() || stopped).then(|| {
            div()
                .flex()
                .flex_none()
                .gap(px(lengths::S_3))
                .px(px(lengths::S_3))
                .py(px(lengths::S_1))
                .bg(colours::BG_ELEVATED.hsla())
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .when_some(status, |el, status| {
                    el.child(mark("docker-logs-matches", div().child(text(status))))
                })
                .when(stopped, |el| {
                    el.child(mark(
                        "docker-logs-ended",
                        div().child(text(t(cx, docker::LOGS_STOPPED_STATUS, &[]))),
                    ))
                })
                .into_any_element()
        })
    }
}

impl Render for LogsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut log = log_lines(
            "docker-log",
            self.shown.clone(),
            t(cx, common::NO_OUTPUT_EMPTY_HINT, &[]),
            t(cx, docker::LOGS_JUMP_TO_LATEST_LABEL, &[]),
        )
        .wrap(self.wrap)
        .timestamps(self.timestamps)
        .needle(self.filter.filter().trim().to_owned())
        .follow(self.follow)
        .on_follow_change(follow_into(|this: &mut Self| &mut this.follow, cx))
        .flush();
        if let Some(error) = &self.error {
            log = log.error(error.clone());
        }
        let toolbar = self.toolbar(window, cx);
        let footer = self.footer(cx);
        mark(
            "docker-logs",
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(toolbar)
                .child(div().flex_1().min_h_0().child(log))
                .when_some(footer, gpui::ParentElement::child),
        )
    }
}
