//! The response area: status line, messages, metadata and history of a call.

use kira_ui::forms::ToggleVariant;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::{ScrollThumbs as _, ThumbsOf as _};
use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement as _, ListAlignment,
    ListState, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, list,
    px,
};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, shared, studio};
use kira_i18n::{Arg, Translator, format};
use kira_studio::api::grpc::{ResponsePane, code_name};
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::icon::icon;
use kira_ui::mark::{caps, mark, painted, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};

use super::history::pairs;
use super::view::GrpcView;
use crate::http::segmented;
use crate::request::{
    Find, FindHost, HistoryHost as _, RequestView as _, Side, plain_bar, tone_chip,
};

/// A stored message and request body are cut at these sizes.
const STORED_MESSAGE_CAP: f64 = 64.0 * 1024.0;
const STORED_REQUEST_CAP: f64 = 256.0 * 1024.0;
const DETAIL_HEIGHT: f32 = 200.0;

/// One message as the list draws it, live or recorded.
struct Shown {
    seq: i64,
    json: String,
    bytes: i64,
    offset_ms: i64,
    truncated: bool,
}

/// The message list's scroll, open rows and their editors.
pub(super) struct Messages {
    list: ListState,
    /// The recorded call or live call the rows belong to.
    source: String,
    first_seq: i64,
    /// Rows the person opened or closed; a single message starts open.
    toggled: HashSet<i64>,
    editors: HashMap<i64, Entity<Editor>>,
}

impl Default for Messages {
    fn default() -> Self {
        Self {
            list: ListState::new(0, ListAlignment::Top, px(200.0)),
            source: String::new(),
            first_seq: 0,
            toggled: HashSet::new(),
            editors: HashMap::new(),
        }
    }
}

fn code_hint(code: i64) -> Message {
    match code {
        0 => shared::GRPC_CODE_HINT_CODE0_TOOLTIP,
        1 => shared::GRPC_CODE_HINT_CODE1_TOOLTIP,
        3 => shared::GRPC_CODE_HINT_CODE3_TOOLTIP,
        4 => shared::GRPC_CODE_HINT_CODE4_TOOLTIP,
        5 => shared::GRPC_CODE_HINT_CODE5_TOOLTIP,
        6 => shared::GRPC_CODE_HINT_CODE6_TOOLTIP,
        7 => shared::GRPC_CODE_HINT_CODE7_TOOLTIP,
        8 => shared::GRPC_CODE_HINT_CODE8_TOOLTIP,
        9 => shared::GRPC_CODE_HINT_CODE9_TOOLTIP,
        10 => shared::GRPC_CODE_HINT_CODE10_TOOLTIP,
        11 => shared::GRPC_CODE_HINT_CODE11_TOOLTIP,
        12 => shared::GRPC_CODE_HINT_CODE12_TOOLTIP,
        13 => shared::GRPC_CODE_HINT_CODE13_TOOLTIP,
        14 => shared::GRPC_CODE_HINT_CODE14_TOOLTIP,
        15 => shared::GRPC_CODE_HINT_CODE15_TOOLTIP,
        16 => shared::GRPC_CODE_HINT_CODE16_TOOLTIP,
        _ => shared::GRPC_CODE_HINT_CODE2_TOOLTIP,
    }
}

/// The one gRPC status chip: tone by code, meaning as tooltip.
pub(super) fn status_chip(testid: &'static str, code: i64, name: &str, cx: &App) -> AnyElement {
    let tone = match code {
        0 => "ok",
        4 | 8 | 14 => "warn",
        _ => "error",
    };
    let name = if name.is_empty() {
        code_name(code)
    } else {
        name
    };
    let label = format!("{name} ({code})");
    tone_chip(testid, tone, label, t(cx, code_hint(code), &[]))
}

fn note(testid: &'static str, variant: AlertVariant, message: String) -> AnyElement {
    mark(testid, div().child(alert(variant).child(text(message)))).into_any_element()
}

impl FindHost for GrpcView {
    fn find_state(&self, _: Side) -> &Find {
        &self.find
    }

    fn find_state_mut(&mut self, _: Side) -> &mut Find {
        &mut self.find
    }

    fn findable(&self, side: Side) -> bool {
        side == Side::Response && self.core.state.response_pane == ResponsePane::Messages
    }

    /// The first open message.
    fn find_targets(&self, side: Side) -> Vec<Entity<Editor>> {
        let open = self
            .messages
            .editors
            .iter()
            .filter(|(seq, _)| self.expanded(**seq))
            .min_by_key(|(seq, _)| **seq);
        match open {
            Some((_, editor)) if self.findable(side) => vec![editor.clone()],
            _ => Vec::new(),
        }
    }

    fn find_editors(&self, _: Side) -> Vec<Entity<Editor>> {
        self.messages.editors.values().cloned().collect()
    }
}

impl GrpcView {
    pub(super) fn show_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |state| {
            state.response_pane = ResponsePane::Messages;
        });
    }

    fn message_count_held(&self) -> usize {
        match &self.history.viewing {
            Some(snapshot) => snapshot.messages.len(),
            None => self.run.messages.len(),
        }
    }

    fn message_at(&self, ix: usize) -> Option<Shown> {
        match &self.history.viewing {
            Some(snapshot) => snapshot.messages.get(ix).map(|m| Shown {
                seq: m.seq,
                json: m.json.clone(),
                bytes: m.wire_bytes,
                offset_ms: m.offset_ms,
                truncated: m.truncated,
            }),
            None => self.run.messages.get(ix).map(|m| Shown {
                seq: m.seq,
                json: m.json.clone(),
                bytes: m.wire_bytes,
                offset_ms: m.offset_ms,
                truncated: false,
            }),
        }
    }

    fn expanded(&self, seq: i64) -> bool {
        self.messages.toggled.contains(&seq) != (self.message_count_held() == 1)
    }

    /// Brings the list in step with the messages shown: a stream appends and drops the oldest.
    fn sync_messages(&mut self) {
        let source = match &self.history.viewing {
            Some(snapshot) => snapshot.entry.id.clone(),
            None => format!("live-{}", self.run.started),
        };
        let held = self.message_count_held();
        let first = self.message_at(0).map_or(0, |m| m.seq);
        let messages = &mut self.messages;
        let had = messages.list.item_count();
        if messages.source != source || held < had && first == messages.first_seq {
            messages.source = source;
            messages.toggled.clear();
            messages.editors.clear();
            messages.list.reset(held);
        } else {
            let dropped = usize::try_from(first - messages.first_seq)
                .unwrap_or_default()
                .min(had);
            if had > 0 && dropped > 0 {
                messages.list.splice(0..dropped, 0);
                messages.editors.retain(|seq, _| *seq >= first);
            }
            let had = messages.list.item_count();
            if held > had {
                messages.list.splice(had..had, held - had);
                // The single message that started open stays as it was drawn.
                if had == 1 {
                    messages.list.remeasure_items(0..1);
                }
            }
        }
        messages.first_seq = first;
    }

    fn toggle_message(&mut self, ix: usize, seq: i64, cx: &mut Context<Self>) {
        if !self.messages.toggled.remove(&seq) {
            self.messages.toggled.insert(seq);
        }
        self.messages.list.remeasure_items(ix..ix + 1);
        cx.notify();
    }

    fn message_editor(
        &mut self,
        seq: i64,
        json: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Editor> {
        if let Some(editor) = self.messages.editors.get(&seq) {
            return editor.clone();
        }
        let options = EditorOptions {
            language: EditorLanguage::Json,
            label: t(cx, common::BODY_LABEL, &[]).into(),
            readonly: true,
            flush: true,
            soft_wrap: true,
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, json, window, cx);
        self.messages.editors.insert(seq, editor.clone());
        editor
    }

    fn message_row(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(message) = self.message_at(ix) else {
            return div().into_any_element();
        };
        let seq = message.seq;
        let translator = Translator::new(Clock::locale(cx).clone());
        let duration = format::duration(&translator, message.offset_ms as f64);
        let offset = t(
            cx,
            studio::GRPC_RESPONSE_OFFSET_STATUS,
            &[("duration", duration.into())],
        );
        let size = format::bytes(message.bytes as f64);
        let number = format!("#{seq}");
        // A list shapes rows it does not paint, to size itself.
        for run in [&offset, &size, &number] {
            painted(run);
        }
        let view = cx.weak_entity();
        let mut head = div()
            .id(gpui::SharedString::from(format!("grpc-message-{seq}")))
            .flex()
            .items_center()
            .h(kira_core::view::tree_panel::row_height(cx))
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .cursor_pointer()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(mark(
                "grpc-message-offset",
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(offset)),
            ))
            .child(div().child(text(size)))
            .on_click(move |_, _, cx| {
                view.update(cx, |view, cx| view.toggle_message(ix, seq, cx))
                    .ok();
            });
        if message.truncated {
            let size = [("size", Arg::from(format::bytes(STORED_MESSAGE_CAP)))];
            let tip = t(cx, studio::GRPC_RESPONSE_MESSAGE_CUT_TOOLTIP, &size);
            let warning = div()
                .id(gpui::SharedString::from(format!("grpc-truncated-{seq}")))
                .text_color(colours::WARN.hsla())
                .child(icon("warning"))
                .delayed_tooltip(kira_ui::overlay::tooltip_of(
                    kira_ui::overlay::tooltip_card(tip),
                ));
            head = head.child(mark("grpc-message-truncated", warning));
        }
        head = head.child(div().flex_1()).child(div().child(text(number)));
        let mut entry = div().flex().flex_col().w_full().child(head);
        if self.expanded(seq) {
            let editor = self.message_editor(seq, message.json, window, cx);
            entry = entry.child(div().h(px(DETAIL_HEIGHT)).child(editor));
        }
        mark("grpc-message-entry", entry).into_any_element()
    }

    fn message_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.sync_messages();
        let body = if self.message_count_held() == 0 {
            self.empty_answer(cx)
        } else {
            let view = cx.weak_entity();
            list(self.messages.list.clone(), move |ix, window, cx| {
                view.update(cx, |view, cx| view.message_row(ix, window, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            })
            .size_full()
            .thumbs_of(&self.messages.list)
            .into_any_element()
        };
        mark("grpc-message-list", div().size_full().min_h_0().child(body)).into_any_element()
    }

    fn metadata_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let (header, trailer) = match (&self.history.viewing, &self.run.result) {
            (Some(snapshot), _) => (pairs(&snapshot.header), pairs(&snapshot.trailer)),
            (None, Some(result)) => {
                let live = |rows: &[kira_wire::grpcclient::MetaPair]| {
                    rows.iter()
                        .map(|p| (p.name.clone(), p.value.clone()))
                        .collect()
                };
                (live(&result.header), live(&result.trailer))
            }
            (None, None) => (Vec::new(), Vec::new()),
        };
        let section = |title: Message, none: Message, rows: Vec<(String, String)>| {
            let mut column = div().flex().flex_col().gap(px(lengths::S_2)).child(
                div()
                    .flex()
                    .items_center()
                    .h(px(lengths::CONTROL_H_SM))
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(caps(t(cx, title, &[]))),
            );
            if rows.is_empty() {
                column = column.child(div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                    cx,
                    none,
                    &[],
                ))));
            }
            column.children(rows.into_iter().map(|(name, value)| {
                div()
                    .flex()
                    .gap(px(lengths::S_5))
                    .font_family("JetBrains Mono")
                    .child(
                        div()
                            .flex_none()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(name)),
                    )
                    .child(div().flex_1().min_w_0().child(text(value)))
            }))
        };
        let column = div()
            .id("grpc-response-metadata-scroll")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(lengths::S_4))
            .p(px(lengths::S_3))
            .child(section(
                studio::GRPC_RESPONSE_HEADER_LABEL,
                studio::GRPC_RESPONSE_NO_HEADER_EMPTY,
                header,
            ))
            .child(section(
                studio::GRPC_RESPONSE_TRAILER_LABEL,
                studio::GRPC_RESPONSE_NO_TRAILER_EMPTY,
                trailer,
            ))
            .thumbs();
        mark("grpc-response-metadata", column).into_any_element()
    }

    /// Code, time and totals of the call shown.
    fn status_items(&self, cx: &App) -> Vec<AnyElement> {
        let shown = match (&self.history.viewing, &self.run.result) {
            (Some(s), _) => Some((
                s.entry.code,
                s.entry.code_name.clone(),
                s.entry.elapsed_ms,
                s.entry.message_count,
                s.entry.message_bytes,
            )),
            (None, Some(r)) => Some((
                i64::from(r.code),
                r.code_name.clone(),
                r.elapsed_ms,
                self.run.count,
                self.run.bytes,
            )),
            (None, None) => None,
        };
        let Some((code, name, elapsed, count, bytes)) = shown else {
            return vec![div().flex_1().into_any_element()];
        };
        let translator = Translator::new(Clock::locale(cx).clone());
        let summary = t(
            cx,
            studio::GRPC_RESPONSE_SUMMARY_STATUS,
            &[
                ("count", Arg::from(count)),
                ("size", Arg::from(format::bytes(bytes as f64))),
            ],
        );
        let subtle = |testid: &'static str, value: String| {
            mark(
                testid,
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(value)),
            )
            .into_any_element()
        };
        vec![
            status_chip("grpc-status-chip", code, &name, cx),
            div().flex_1().into_any_element(),
            subtle(
                "grpc-elapsed",
                format::duration(&translator, elapsed as f64),
            ),
            subtle("grpc-message-summary", summary),
        ]
    }

    /// The strips under the status row: what was viewed, cut, stopped or dropped.
    fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notes = Vec::new();
        let status = match &self.history.viewing {
            Some(snapshot) => snapshot.entry.status_message.clone(),
            None => self
                .run
                .result
                .as_ref()
                .map(|r| r.status_message.clone())
                .unwrap_or_default(),
        };
        if !status.is_empty() {
            notes.push(
                mark(
                    "grpc-status-message",
                    div()
                        .px(px(lengths::S_3))
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(text(status)),
                )
                .into_any_element(),
            );
        }
        let held = self.message_count_held();
        if let Some(snapshot) = &self.history.viewing {
            let time = format::clock_time(history_at(&snapshot.entry.called_at), &Clock::zone(cx))
                .unwrap_or_default();
            let args = [
                ("time", Arg::from(time)),
                ("method", Arg::from(snapshot.method.as_str())),
            ];
            let viewing = t(cx, studio::GRPC_RESPONSE_VIEWING_STATUS, &args);
            let back = if self.run.result.is_some() {
                studio::GRPC_RESPONSE_BACK_TO_LATEST_LABEL
            } else {
                common::ACTION_CLOSE_LABEL
            };
            let view = cx.weak_entity();
            let button = action_button("grpc-history-back")
                .label(t(cx, back, &[]))
                .variant(ButtonVariant::Link)
                .on_press(move |_, cx| {
                    view.update(cx, |view, cx| {
                        view.history.show_live();
                        cx.notify();
                    })
                    .ok();
                });
            notes.push(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(note(
                        "grpc-history-band",
                        AlertVariant::Info,
                        viewing,
                    )))
                    .child(button)
                    .into_any_element(),
            );
            if snapshot.messages_elided {
                let args = [
                    ("shown", Arg::from(held as i64)),
                    ("total", Arg::from(snapshot.entry.message_count)),
                ];
                let message = t(cx, studio::GRPC_RESPONSE_FIRST_MESSAGES_DESCRIPTION, &args);
                notes.push(note(
                    "grpc-history-messages-elided",
                    AlertVariant::Info,
                    message,
                ));
            }
            if snapshot.request_message_truncated {
                let args = [("size", Arg::from(format::bytes(STORED_REQUEST_CAP)))];
                let message = t(cx, studio::GRPC_RESPONSE_REQUEST_CUT_DESCRIPTION, &args);
                notes.push(note(
                    "grpc-request-message-truncated",
                    AlertVariant::Info,
                    message,
                ));
            }
            if snapshot.metadata_elided {
                let message = t(cx, studio::GRPC_RESPONSE_METADATA_ELIDED_DESCRIPTION, &[]);
                notes.push(note(
                    "grpc-history-metadata-elided",
                    AlertVariant::Info,
                    message,
                ));
            }
        }
        if self.run.cancelled {
            let args = [("count", Arg::from(self.run.messages.len() as i64))];
            let message = t(cx, studio::GRPC_RESPONSE_STOPPED_DESCRIPTION, &args);
            notes.push(note("grpc-stopped-strip", AlertVariant::Warn, message));
        }
        if self.history.viewing.is_none() && self.run.count > self.run.messages.len() as i64 {
            let args = [
                ("shown", Arg::from(self.run.messages.len() as i64)),
                ("total", Arg::from(self.run.count)),
            ];
            let message = t(cx, studio::GRPC_RESPONSE_RECENT_MESSAGES_DESCRIPTION, &args);
            notes.push(note(
                "grpc-live-messages-elided",
                AlertVariant::Info,
                message,
            ));
        }
        notes
    }

    pub(super) fn response_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pane = match self.core.state.response_pane {
            ResponsePane::Messages => "messages",
            ResponsePane::Metadata => "metadata",
            ResponsePane::History => "history",
        };
        let view = cx.weak_entity();
        let panes = segmented(
            "grpc-response-pane-toggle",
            "grpc-response-pane",
            vec![
                (
                    "messages",
                    t(cx, studio::GRPC_RESPONSE_PANE_MESSAGES_OPTION, &[]),
                ),
                ("metadata", t(cx, studio::GRPC_PANE_METADATA_OPTION, &[])),
                ("history", t(cx, common::MODULE_HISTORY_LABEL, &[])),
            ],
            pane,
            ToggleVariant::Default,
            move |value, window, cx| {
                let next = match value {
                    "metadata" => ResponsePane::Metadata,
                    "history" => ResponsePane::History,
                    _ => ResponsePane::Messages,
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.response_pane = next);
                })
                .ok();
            },
        );
        let bar = plain_bar()
            .children(self.status_items(cx))
            .children(self.find_toggle(Side::Response, "grpc-find-toggle", cx))
            .child(panes);
        let mut column = div().flex().flex_col().size_full().min_h_0();
        if let Some(error) = self.run.error.clone() {
            column = column.child(note("grpc-call-error", AlertVariant::Error, error));
        }
        column = column.child(mark("response-status-row", bar));
        column = column.children(self.find_bar(Side::Response, cx));
        column = column.children(self.notes(cx));
        let content = match self.core.state.response_pane {
            ResponsePane::Messages => self.message_list(cx),
            ResponsePane::Metadata => self.metadata_view(cx),
            ResponsePane::History => self.history_pane(cx),
        };
        column = column.child(div().flex_1().min_h_0().child(content));
        mark("grpc-response-pane", column).into_any_element()
    }
}
