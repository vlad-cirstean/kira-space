//! One comment thread or composer, drawn under its line.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Task, WeakEntity,
    Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use kira_core::shortcuts::{self, ShortcutId};
use kira_core::text::short_sha;
use kira_core::text::t;
use kira_git_state::review_request::{Post, ReviewRequest, closed_hint};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git, space};
use kira_ui::controls::{
    ActionButton, AlertVariant, ButtonSize, ButtonVariant, Tone, action_button, alert, badge,
};
use kira_ui::forms::{ToggleItem, form_textarea, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitreview::{CommentAnchor, LineRange};
use kira_wire::gitsession::CommentEntry;

use super::source::{Draft, ReviewSource, Write};

const QUESTION: &str = "question";
const CHANGE: &str = "change";
const HOST: &str = "host";
/// The composer's text area grows from here to the thread's cap.
const ROWS: (usize, usize) = (3, 200);

pub(super) struct Closed;

enum Mode {
    View,
    Compose,
    Edit,
}

/// The change request a line comment may post to.
struct HostTarget {
    number: i64,
    short: String,
    /// Why a post is refused right now.
    blocked: Option<String>,
}

pub(super) struct Thread {
    source: Rc<dyn ReviewSource>,
    range: LineRange,
    comment: Option<CommentEntry>,
    mode: Mode,
    kind: &'static str,
    input: Entity<TextareaState>,
    requests: Option<WeakEntity<ReviewRequest>>,
    /// The number and short word of the request a comment just landed on.
    posted: Option<(i64, String)>,
    error: Option<String>,
    running: Option<Task<()>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The height it scrolls within.
    cap: Rc<dyn Fn() -> Pixels>,
    _input: Subscription,
    _host: Option<Subscription>,
}

impl EventEmitter<Closed> for Thread {}

impl Focusable for Thread {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The lines a comment on `range` hangs under, and the words for a moved or lost anchor.
fn anchor_note(comment: &CommentEntry, branch: &str, cx: &App) -> Option<String> {
    let message = if comment.anchor == CommentAnchor::REMOVED {
        space::REPO_VIEW_ANCHOR_REMOVED_STATUS
    } else if comment.anchor == CommentAnchor::STALE {
        space::REPO_VIEW_ANCHOR_STALE_STATUS
    } else {
        return None;
    };
    let sha = short_sha(&comment.anchor_sha).to_owned();
    let params = [
        ("branch", Arg::Text(branch.to_owned())),
        ("sha", Arg::Text(sha)),
    ];
    Some(t(cx, message, &params))
}

impl Thread {
    pub(super) fn new(
        source: Rc<dyn ReviewSource>,
        range: LineRange,
        comment: Option<CommentEntry>,
        requests: Option<WeakEntity<ReviewRequest>>,
        cap: Rc<dyn Fn() -> Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(ROWS.0, ROWS.1));
        let placeholder = t(cx, space::REPO_VIEW_COMMENT_PLACEHOLDER, &[]);
        input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
        let typed = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let host = requests
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .map(|requests| cx.observe(&requests, |_, _, cx| cx.notify()));
        let focus = cx.focus_handle();
        let mode = match comment {
            Some(_) => {
                window.focus(&focus, cx);
                Mode::View
            }
            None => {
                window.focus(&input.focus_handle(cx), cx);
                Mode::Compose
            }
        };
        Self {
            source,
            range,
            comment,
            mode,
            kind: QUESTION,
            input,
            requests,
            posted: None,
            error: None,
            running: None,
            focus,
            scroll: ScrollHandle::new(),
            cap,
            _input: typed,
            _host: host,
        }
    }

    /// Takes the comment as the last read holds it.
    pub(super) fn show(&mut self, comment: CommentEntry, cx: &mut Context<Self>) {
        self.comment = Some(comment);
        cx.notify();
    }

    pub(super) fn comment_id(&self) -> Option<&str> {
        self.comment.as_ref().map(|comment| comment.id.as_str())
    }

    fn host(&self, cx: &App) -> Option<HostTarget> {
        let tip = self.source.tip()?;
        let requests = self.requests.as_ref()?.upgrade()?;
        let state = requests.read(cx).state().filter(|s| s.kind == "ok")?;
        let short = state.host.change_request_short.clone();
        let params = [("short", Arg::Text(short.clone()))];
        let blocked = closed_hint(&state.state)
            .map(|hint| t(cx, hint, &params))
            .or_else(|| {
                (state.head_sha != tip)
                    .then(|| t(cx, git::REVIEW_COMMENTS_HOST_HEAD_MOVED_ERROR, &params))
            });
        Some(HostTarget {
            number: state.number,
            short,
            blocked,
        })
    }

    fn body(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    /// Runs a write; `landed` follows a success and a failure is shown.
    fn run(
        &mut self,
        write: Write,
        cx: &mut Context<Self>,
        landed: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.error = None;
        self.running = Some(cx.spawn(async move |this, cx| {
            let done = write.await;
            this.update(cx, |this, cx| {
                this.running = None;
                match done {
                    Ok(()) => landed(this, cx),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let body = self.body(cx);
        if body.is_empty() || self.running.is_some() || self.posted.is_some() {
            return;
        }
        let kind = match self.kind {
            CHANGE => CHANGE,
            _ => QUESTION,
        };
        match self.mode {
            Mode::Edit => {
                let Some(id) = self.comment.as_ref().map(|c| c.id.clone()) else {
                    return;
                };
                let edit = self.source.edit(id, body, kind, cx);
                self.run(edit, cx, |this, _| this.mode = Mode::View);
            }
            Mode::Compose if self.kind == HOST => self.post(body, cx),
            Mode::Compose => {
                let draft = Draft {
                    range: self.range.clone(),
                    body,
                    kind,
                };
                let added = self.source.add(draft, cx);
                self.run(added, cx, |_, cx| cx.emit(Closed));
            }
            Mode::View => {}
        }
    }

    fn post(&mut self, body: String, cx: &mut Context<Self>) {
        let Some(target) = self.host(cx).filter(|target| target.blocked.is_none()) else {
            return;
        };
        let Some(requests) = self.requests.as_ref().and_then(WeakEntity::upgrade) else {
            return;
        };
        let post = Post::Line {
            number: target.number,
            path: self.source.path().to_owned(),
            range: self.range.clone(),
            head_sha: self.source.tip().unwrap_or_default().to_owned(),
            body,
        };
        let sent = requests.update(cx, |requests, cx| requests.post(post, cx));
        let params = [("short", Arg::Text(target.short.clone()))];
        let disabled = t(cx, space::ADE_REVIEW_ACTIONS_ERROR_DISABLED_BODY, &[]);
        let moved = t(cx, git::REVIEW_COMMENTS_HOST_HEAD_MOVED_ERROR, &params);
        let write = cx.background_executor().spawn(async move {
            let posted = sent.await?;
            match posted.kind.as_str() {
                "ok" => Ok(()),
                "headMoved" => Err(moved),
                "unavailable" => Err(posted.status.map(|s| s.reason).unwrap_or(disabled)),
                _ => Err(disabled),
            }
        });
        let landed = (target.number, target.short);
        self.run(write, cx, move |this, _| this.posted = Some(landed));
    }

    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(comment) = self.comment.clone() else {
            return;
        };
        self.kind = match comment.kind.as_str() {
            CHANGE => CHANGE,
            _ => QUESTION,
        };
        self.input.update(cx, |input, cx| {
            input.set_value(comment.body, window, cx);
        });
        window.focus(&self.input.focus_handle(cx), cx);
        self.error = None;
        self.mode = Mode::Edit;
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Edit => {
                self.error = None;
                self.mode = Mode::View;
                window.focus(&self.focus, cx);
                cx.notify();
            }
            Mode::Compose | Mode::View => cx.emit(Closed),
        }
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "escape" {
            cx.stop_propagation();
            self.cancel(window, cx);
        } else if key.key == "enter" && key.modifiers.secondary(cx) {
            cx.stop_propagation();
            self.submit(cx);
        }
    }

    fn state_button(&self, comment: &CommentEntry, cx: &mut Context<Self>) -> ActionButton {
        let addressed = comment.state == "addressed";
        let (next, icon, message) = match addressed {
            true => ("open", "issue-reopened", common::ACTION_REOPEN_LABEL),
            false => (
                "addressed",
                "check",
                git::REVIEW_COMMENTS_MARK_ADDRESSED_LABEL,
            ),
        };
        let id = comment.id.clone();
        let press = cx.listener(move |this, (): &(), _, cx| {
            if this.running.is_none() {
                let set = this.source.set_state(id.clone(), next, cx);
                this.run(set, cx, |_, cx| cx.emit(Closed));
            }
        });
        button("review-thread-state", icon, t(cx, message, &[]))
            .pending(self.running.is_some())
            .on_press(move |window, cx| press(&(), window, cx))
    }

    fn view(&self, comment: &CommentEntry, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let muted = colours::FG_MUTED.hsla();
        let kind = match comment.kind.as_str() {
            CHANGE => git::REVIEW_COMMENTS_KIND_CHANGE_LABEL,
            _ => common::KIND_QUESTION_LABEL,
        };
        let state = match comment.state.as_str() {
            "addressed" => git::REVIEW_COMMENTS_STATE_ADDRESSED_LABEL,
            _ => common::ACTION_OPEN_LABEL,
        };
        let note = anchor_note(comment, self.source.branch(), cx).map(|note| {
            div()
                .italic()
                .text_color(colours::WARN.hsla())
                .child(text(note))
                .into_any_element()
        });
        let chips = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .text_scale(TextSize::Sm)
            .text_color(muted)
            .child(badge("review-thread-kind-chip").label(t(cx, kind, &[])))
            .child(badge("review-thread-state-chip").label(t(cx, state, &[])));
        let body = mark(
            "review-thread-body",
            div().child(text(comment.body.clone())),
        );
        let reply = (!comment.reply.is_empty()).then(|| {
            let reply = div()
                .border_l_2()
                .border_color(colours::BORDER.hsla())
                .pl_2()
                .text_color(muted)
                .child(text(comment.reply.clone()));
            mark("review-thread-reply", reply).into_any_element()
        });
        let edit = cx.listener(|this, (): &(), window, cx| this.start_edit(window, cx));
        let id = comment.id.clone();
        let delete = cx.listener(move |this, (): &(), _, cx| {
            if this.running.is_none() {
                let removed = this.source.remove(id.clone(), cx);
                this.run(removed, cx, |_, cx| cx.emit(Closed));
            }
        });
        let close = cx.listener(|_, (): &(), _, cx| cx.emit(Closed));
        let buttons = row()
            .child(self.state_button(comment, cx))
            .child(
                button(
                    "review-thread-edit",
                    "edit",
                    t(cx, common::ACTION_EDIT_LABEL, &[]),
                )
                .on_press(move |window, cx| edit(&(), window, cx)),
            )
            .child(
                button(
                    "review-thread-close",
                    "close",
                    t(cx, common::ACTION_CLOSE_LABEL, &[]),
                )
                .on_press(move |window, cx| close(&(), window, cx)),
            )
            .child(
                button(
                    "review-thread-delete",
                    "trash",
                    t(cx, common::ACTION_DELETE_LABEL, &[]),
                )
                .tone(Tone::Error)
                .pending(self.running.is_some())
                .on_press(move |window, cx| delete(&(), window, cx)),
            );
        note.into_iter()
            .chain([chips.into_any_element(), body.into_any_element()])
            .chain(reply)
            .chain(self.failure())
            .chain([buttons.into_any_element()])
            .collect()
    }

    fn failure(&self) -> Option<gpui::AnyElement> {
        let error = self.error.clone()?;
        let said = alert(AlertVariant::Error).child(text(error));
        Some(mark("review-thread-error", div().child(said)).into_any_element())
    }

    fn posted(&self, number: i64, short: &str, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let params = [
            ("short", Arg::Text(short.to_owned())),
            ("number", Arg::Count(number)),
        ];
        let said = t(cx, git::REVIEW_COMMENTS_HOST_POSTED_STATUS, &params);
        let said = alert(AlertVariant::Info).child(text(said));
        let close = cx.listener(|_, (): &(), _, cx| cx.emit(Closed));
        let button = button(
            "review-thread-posted-close",
            "close",
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .on_press(move |window, cx| close(&(), window, cx));
        vec![
            mark("review-thread-posted", div().child(said)).into_any_element(),
            row().child(button).into_any_element(),
        ]
    }

    fn compose(&mut self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let editing = matches!(self.mode, Mode::Edit);
        let host = (!editing).then(|| self.host(cx)).flatten();
        if host.is_none() && self.kind == HOST {
            self.kind = QUESTION;
        }
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let mut kinds = vec![
            item(QUESTION, t(cx, common::KIND_QUESTION_LABEL, &[])),
            item(CHANGE, t(cx, git::REVIEW_COMMENTS_KIND_CHANGE_LABEL, &[])),
        ];
        if let Some(host) = &host {
            let params = [("short", Arg::Text(host.short.clone()))];
            kinds.push(item(
                HOST,
                t(cx, git::REVIEW_COMMENTS_KIND_HOST_LABEL, &params),
            ));
        }
        let pick = cx.listener(|this, value: &Option<&'static str>, _, cx| {
            if let Some(value) = value {
                this.kind = value;
                cx.notify();
            }
        });
        let kinds = toggle_group("review-thread-kind", kinds, vec![self.kind.into()]).on_change(
            move |selected, window, cx| {
                let value = [QUESTION, CHANGE, HOST]
                    .into_iter()
                    .find(|value| selected.iter().any(|s| s == value));
                pick(&value, window, cx);
            },
        );
        let to_host = host.as_ref().filter(|_| self.kind == HOST);
        let hint = to_host.map(|host| {
            let said = host.blocked.clone().unwrap_or_else(|| {
                let params = [
                    ("short", Arg::Text(host.short.clone())),
                    ("number", Arg::Count(host.number)),
                ];
                t(cx, git::REVIEW_COMMENTS_HOST_HINT, &params)
            });
            let hint = div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(said));
            mark("review-thread-host-hint", hint).into_any_element()
        });
        let blocked = to_host.is_some_and(|host| host.blocked.is_some());
        let (testid, icon, label) = if editing {
            let label = t(cx, common::ACTION_SAVE_LABEL, &[]);
            ("review-thread-save", "save", label)
        } else if let Some(host) = to_host {
            let params = [("short", Arg::Text(host.short.clone()))];
            let label = t(cx, git::REVIEW_COMMENTS_HOST_SEND_LABEL, &params);
            ("review-thread-send", "comment", label)
        } else {
            let label = t(cx, common::COMMENT_LABEL, &[]);
            ("review-thread-send", "comment", label)
        };
        let cancel = cx.listener(|this, (): &(), window, cx| this.cancel(window, cx));
        let send = cx.listener(|this, (): &(), _, cx| this.submit(cx));
        let empty = self.body(cx).is_empty();
        let buttons = row()
            .child(
                action_button("review-thread-cancel")
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::Kira)
                    .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                    .shortcut(shortcuts::chord(ShortcutId::FormCancel, cx))
                    .on_press(move |window, cx| cancel(&(), window, cx)),
            )
            .child(
                action_button(testid)
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::Kira)
                    .icon(icon)
                    .label(label)
                    .shortcut(shortcuts::chord(ShortcutId::FormSubmit, cx))
                    .pending(self.running.is_some())
                    .disabled(empty || blocked)
                    .on_press(move |window, cx| send(&(), window, cx)),
            );
        let input = form_textarea("review-thread-input", &self.input).label(t(
            cx,
            common::COMMENT_LABEL,
            &[],
        ));
        [kinds.into_any_element(), input.into_any_element()]
            .into_iter()
            .chain(hint)
            .chain(self.failure())
            .chain([buttons.into_any_element()])
            .collect()
    }
}

fn row() -> gpui::Div {
    div().flex().flex_wrap().justify_end().gap(px(lengths::S_2))
}

fn button(testid: &'static str, icon: &'static str, label: String) -> ActionButton {
    action_button(testid)
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Kira)
        .icon(icon)
        .label(label)
}

impl Render for Thread {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let children = match (&self.mode, self.posted.clone(), self.comment.clone()) {
            (Mode::View, _, Some(comment)) => self.view(&comment, cx),
            (_, Some((number, short)), _) => self.posted(number, &short, cx),
            _ => self.compose(cx),
        };
        let thread = div()
            .id("review-thread")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            // The diff below keeps its place while the pointer is over the thread: its wheel
            // handler runs before this one and asks only whether it is hit.
            .occlude()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .max_h((self.cap)())
            .w_full()
            .bg(colours::BG_ELEVATED.hsla())
            // The content keeps its height, so that the thread scrolls instead of squeezing it.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(lengths::S_2))
                    .py_2()
                    .px_3()
                    .children(children),
            );
        mark("review-thread", thread).scroll(&self.scroll)
    }
}
