//! The dialog that posts a review or a conversation comment to the change request.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, Styled as _, Subscription, WeakEntity,
    Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use kira_core::shortcuts::{self, ShortcutId};
use kira_core::text::t;
use kira_core::view::dialog_host::{DialogHost, DialogView, discard_and_close, guarded};
use kira_git_state::review_request::{Post, ReviewRequest};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::form_textarea;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitrpc::ChangeRequestReviewStateResult;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    Approve,
    Comment,
    RequestChanges,
    Conversation,
}

impl Mode {
    pub(crate) const REVIEWS: [Self; 3] = [Self::Comment, Self::Approve, Self::RequestChanges];

    /// The host's word for the event; also the mark of its menu row.
    pub(crate) fn event(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Comment | Self::Conversation => "comment",
            Self::RequestChanges => "requestChanges",
        }
    }
}

/// The host's short word for a change request, or the neutral one before the host is known.
pub(crate) fn short(state: Option<&ChangeRequestReviewStateResult>, cx: &gpui::App) -> String {
    state
        .map(|s| s.host.change_request_short.clone())
        .filter(|short| !short.is_empty())
        .unwrap_or_else(|| t(cx, common::GIT_HOST_CHANGE_REQUEST_SHORT_LABEL, &[]))
}

/// The head of the request is not the local branch's; false when the branch is gone locally.
pub(crate) fn head_stale(state: &ChangeRequestReviewStateResult) -> bool {
    !state.local_head_sha.is_empty() && state.local_head_sha != state.head_sha
}

/// Why `mode` cannot be posted, if it cannot.
pub(crate) fn blocked(
    state: &ChangeRequestReviewStateResult,
    mode: Mode,
    cx: &gpui::App,
) -> Option<String> {
    if mode == Mode::Conversation {
        return None;
    }
    let message = match state.state.as_str() {
        "merged" => space::ADE_REVIEW_ACTIONS_MERGED_HINT,
        "closed" => space::ADE_REVIEW_ACTIONS_CLOSED_HINT,
        _ if state.own && mode != Mode::Comment => space::ADE_REVIEW_ACTIONS_OWN_HINT,
        _ => return None,
    };
    Some(t(
        cx,
        message,
        &[("short", Arg::Text(short(Some(state), cx)))],
    ))
}

/// The short id of a commit.
pub(crate) fn short_sha(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Said after a post succeeded.
pub(crate) type Posted = std::rc::Rc<dyn Fn(Mode, &mut gpui::App)>;

pub(crate) struct Submit {
    owner: WeakEntity<DialogHost<Self>>,
    requests: Entity<ReviewRequest>,
    mode: Mode,
    body: Entity<TextareaState>,
    posting: bool,
    error: SharedString,
    posted: Posted,
    top: bool,
    _subscriptions: [Subscription; 2],
}

impl DialogView for Submit {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Submit {
    pub(crate) fn new(
        owner: WeakEntity<DialogHost<Self>>,
        requests: Entity<ReviewRequest>,
        mode: Mode,
        posted: Posted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let body = cx.new(|cx| TextareaState::new(window, cx));
        let placeholder = t(cx, space::ADE_REVIEW_ACTIONS_DIALOG_BODY_PLACEHOLDER, &[]);
        body.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx)
        });
        let subscriptions = [
            cx.subscribe(&body, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.observe(&requests, |_, _, cx| cx.notify()),
        ];
        // Submit waits for this read, so a moved head or a merged request is never posted against.
        requests.update(cx, |requests, cx| requests.reload(cx));
        Self {
            owner,
            requests,
            mode,
            body,
            posting: false,
            error: SharedString::default(),
            posted,
            top: true,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.owner
            .update(cx, |owner, cx| owner.close(window, cx))
            .ok();
    }

    fn words(&self, cx: &gpui::App) -> String {
        self.body.read(cx).value().to_string()
    }

    /// Why the last read of the request cannot be trusted; empty while one runs.
    fn refresh_error(&self, cx: &gpui::App) -> String {
        let requests = self.requests.read(cx);
        if requests.fetching() {
            return String::new();
        }
        if let Some(error) = requests.error() {
            return error.to_owned();
        }
        requests
            .state()
            .filter(|state| state.kind == "unavailable")
            .and_then(|state| state.status.as_ref())
            .map(|status| status.reason.clone())
            .unwrap_or_default()
    }

    fn ready(&self, cx: &gpui::App) -> bool {
        let requests = self.requests.read(cx);
        let Some(state) = requests.state().filter(|state| state.kind == "ok") else {
            return false;
        };
        !self.posting
            && !requests.fetching()
            && self.refresh_error(cx).is_empty()
            && blocked(state, self.mode, cx).is_none()
            && (self.mode == Mode::Approve || !self.words(cx).trim().is_empty())
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let Some(state) = self.requests.read(cx).state().cloned() else {
            return;
        };
        let body = self.words(cx);
        let post = if self.mode == Mode::Conversation {
            Post::Comment {
                number: state.number,
                body,
            }
        } else {
            Post::Review {
                number: state.number,
                event: self.mode.event(),
                body,
                head_sha: state.head_sha,
            }
        };
        self.posting = true;
        self.error = SharedString::default();
        let call = self
            .requests
            .update(cx, |requests, cx| requests.post(post, cx));
        cx.spawn_in(window, async move |this, cx| {
            let answer = call.await;
            this.update_in(cx, |this, window, cx| {
                this.posting = false;
                let refused = match answer {
                    Ok(result) if result.kind == "ok" => {
                        (this.posted.clone())(this.mode, cx);
                        this.close(window, cx);
                        return;
                    }
                    Ok(result) => result
                        .status
                        .map(|status| status.reason)
                        .unwrap_or_else(|| {
                            t(cx, space::ADE_REVIEW_ACTIONS_ERROR_DISABLED_BODY, &[])
                        }),
                    Err(error) => error,
                };
                this.error = refused.into();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn head_alert(
        &self,
        state: &ChangeRequestReviewStateResult,
        cx: &gpui::App,
    ) -> Option<AnyElement> {
        if self.mode == Mode::Conversation || !head_stale(state) {
            return None;
        }
        let params = [("short", Arg::Text(short(Some(state), cx)))];
        let hint = t(cx, space::ADE_REVIEW_ACTIONS_HEAD_DIFFERS_HINT, &params);
        let moved = format!(
            "{} \u{2192} {}",
            short_sha(&state.local_head_sha),
            short_sha(&state.head_sha)
        );
        Some(
            mark(
                "ade-review-submit-head",
                div().child(
                    alert(AlertVariant::Warn).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(lengths::S_1))
                            .child(text(hint))
                            .child(div().text_scale(TextSize::Sm).child(text(moved))),
                    ),
                ),
            )
            .into_any_element(),
        )
    }
}

fn failure(testid: &'static str, said: impl Into<SharedString>) -> gpui::Div {
    div().child(mark(
        testid,
        div().child(alert(AlertVariant::Error).child(text(said.into()))),
    ))
}

impl Render for Submit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let requests = self.requests.read(cx);
        let fetching = requests.fetching();
        let state = requests.state().cloned().unwrap_or_default();
        let (title, label) = match self.mode {
            Mode::Approve => (
                space::ADE_REVIEW_ACTIONS_DIALOG_APPROVE_TITLE,
                common::ACTION_APPROVE_LABEL,
            ),
            Mode::Comment => (
                space::ADE_REVIEW_ACTIONS_DIALOG_COMMENT_TITLE,
                space::ADE_REVIEW_ACTIONS_SUBMIT_REVIEW_LABEL,
            ),
            Mode::RequestChanges => (
                space::ADE_REVIEW_ACTIONS_DIALOG_REQUEST_CHANGES_TITLE,
                space::ADE_REVIEW_ACTIONS_REQUEST_CHANGES_LABEL,
            ),
            Mode::Conversation => (
                space::ADE_REVIEW_ACTIONS_DIALOG_CONVERSATION_TITLE,
                common::COMMENT_LABEL,
            ),
        };
        let params = [
            ("short", Arg::Text(short(Some(&state), cx))),
            ("number", Arg::Count(state.number)),
        ];
        let gate = blocked(&state, self.mode, cx);
        let note = gate.clone().unwrap_or_else(|| {
            let message = if self.mode == Mode::Approve {
                space::ADE_REVIEW_ACTIONS_OPTIONAL_HINT
            } else {
                space::ADE_REVIEW_ACTIONS_REQUIRED_HINT
            };
            t(cx, message, &[])
        });
        let note = div()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(note));
        let note = if gate.is_some() {
            mark("ade-review-submit-gate", note).into_any_element()
        } else {
            note.into_any_element()
        };
        let refresh = self.refresh_error(cx);
        let dirty = !self.words(cx).trim().is_empty();
        let press = cx.listener(|this, (): &(), window, cx| this.submit(window, cx));
        let submit = action_button("ade-review-submit")
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .label(t(cx, label, &[]))
            .shortcut(shortcuts::chord(ShortcutId::FormSubmit, cx))
            .pending(self.posting || fetching)
            .disabled(!self.ready(cx))
            .on_press(move |window, cx| press(&(), window, cx));
        let close_label = t(cx, common::ACTION_CLOSE_LABEL, &[]);
        let surface = dialog(
            "ade-review-submit-dialog",
            t(cx, title, &params),
            close_label,
        )
        .size(DialogSize::Md)
        .resizable(
            t(cx, common::DIALOG_RESIZE_WIDTH_LABEL, &[]),
            t(cx, common::DIALOG_RESIZE_HEIGHT_LABEL, &[]),
        )
        .top(self.top)
        .dirty(dirty)
        .initial_focus(&gpui::Focusable::focus_handle(self.body.read(cx), cx))
        .body(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(px(lengths::S_2))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    if key.key == "enter" && key.modifiers.secondary(cx) {
                        cx.stop_propagation();
                        this.submit(window, cx);
                    }
                }))
                .children(self.head_alert(&state, cx))
                .child(
                    div().flex().flex_col().flex_1().min_h(px(96.0)).child(
                        form_textarea("ade-review-submit-body", &self.body)
                            .label(t(cx, common::MESSAGE_LABEL, &[]))
                            .fill(),
                    ),
                )
                .child(note)
                .children((!refresh.is_empty()).then(|| {
                    let params = [("reason", Arg::Text(refresh.clone()))];
                    let said = t(cx, space::ADE_REVIEW_ACTIONS_STATE_FAILED_HINT, &params);
                    failure("ade-review-submit-refresh-error", said)
                }))
                .children((!self.error.is_empty()).then(|| {
                    let number = state.number;
                    let requests = self.requests.clone();
                    let params = [("short", Arg::Text(short(Some(&state), cx)))];
                    failure("ade-review-submit-error", self.error.clone()).child(
                        action_button("ade-review-submit-open")
                            .variant(ButtonVariant::Toolbar)
                            .icon("go-to-file")
                            .label(t(cx, space::ADE_REVIEW_ACTIONS_OPEN_LABEL, &params))
                            .on_press(move |_, cx| {
                                requests.update(cx, |requests, cx| requests.open_page(number, cx));
                            }),
                    )
                })),
        )
        .footer(submit);
        guarded(surface, Self::close, cx).on_discard(discard_and_close(self.owner.clone()))
    }
}
