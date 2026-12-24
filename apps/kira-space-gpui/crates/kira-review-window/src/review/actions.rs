//! The header's action buttons: the Files window of the reviewed branch.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::dialog_host::{DialogHost, run_later};
use kira_core::view::overlays::open_menu;
use kira_git_state::review_request::ReviewRequest;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::adewire::FilesWindowArgs;
use kira_wire::bridge::ADE_TASK_SERVICE_OPEN_FILES_WINDOW;

use super::submit::{Mode, Posted, Submit, blocked, short};

/// How long "posted" stays.
const POSTED: Duration = Duration::from_millis(5000);

pub(crate) struct Actions {
    branch_id: String,
    opening: bool,
    error: SharedString,
    requests: Entity<ReviewRequest>,
    dialog: Entity<DialogHost<Submit>>,
    posted: Option<Mode>,
    clear_posted: Debounce<Self>,
    _observed: Subscription,
}

impl Actions {
    pub(crate) fn new(
        branch_id: String,
        requests: Entity<ReviewRequest>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observed = cx.observe(&requests, |_, _, cx| cx.notify());
        Self {
            branch_id,
            opening: false,
            error: SharedString::default(),
            requests,
            dialog: cx.new(|cx| DialogHost::new(window, cx)),
            posted: None,
            clear_posted: Debounce::new(POSTED),
            _observed: observed,
        }
    }

    /// Where the submit dialog draws: the window's root, which its scrim covers.
    pub(crate) fn dialog(&self) -> Entity<DialogHost<Submit>> {
        self.dialog.clone()
    }

    fn done(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.posted = Some(mode);
        self.clear_posted.call(cx, |this, cx| {
            this.posted = None;
            cx.notify();
        });
        cx.notify();
    }

    fn open_dialog(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let requests = self.requests.clone();
        let me = cx.weak_entity();
        let posted: Posted = Rc::new(move |mode, cx| {
            me.update(cx, |this, cx| this.done(mode, cx)).ok();
        });
        self.dialog.update(cx, |host, cx| {
            host.open(
                |owner, window, cx| Submit::new(owner, requests, mode, posted, window, cx),
                window,
                cx,
            );
        });
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.requests.read(cx).state().cloned() else {
            return;
        };
        let handle = window.window_handle();
        let me = cx.weak_entity();
        let items = Mode::REVIEWS
            .into_iter()
            .map(|mode| {
                let label = match mode {
                    Mode::Approve => common::ACTION_APPROVE_LABEL,
                    Mode::RequestChanges => space::ADE_REVIEW_ACTIONS_REQUEST_CHANGES_LABEL,
                    Mode::Comment | Mode::Conversation => common::COMMENT_LABEL,
                };
                let gate = blocked(&state, mode, cx);
                let entry = Entry {
                    id: mode.event().into(),
                    test_id: Some(format!("ade-review-action-{}", mode.event()).into()),
                    label: t(cx, label, &[]).into(),
                    disabled: gate.is_some(),
                    hint: gate.map(Into::into),
                    ..Entry::default()
                };
                let me = me.clone();
                MenuItem::item(entry, move |cx| {
                    run_later(me.clone(), handle, cx, move |this, window, cx| {
                        this.open_dialog(mode, window, cx);
                    });
                })
            })
            .collect();
        open_menu(window, window.mouse_position(), items, cx);
    }

    /// "Review posted" and the like, with a way to the request's page.
    fn status(&self, number: i64, short: String, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = match self.posted? {
            Mode::Conversation => space::ADE_REVIEW_ACTIONS_POSTED_COMMENT_STATUS,
            _ => space::ADE_REVIEW_ACTIONS_POSTED_REVIEW_STATUS,
        };
        let requests = self.requests.clone();
        let open = t(
            cx,
            space::ADE_REVIEW_ACTIONS_OPEN_LABEL,
            &[("short", Arg::Text(short))],
        );
        Some(
            mark(
                "ade-review-posted",
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, message, &[])))
                    .child(
                        action_button("ade-review-posted-open")
                            .variant(ButtonVariant::Link)
                            .label(open)
                            .on_press(move |_, cx| {
                                requests.update(cx, |requests, cx| requests.open_page(number, cx));
                            }),
                    ),
            )
            .into_any_element(),
        )
    }

    /// The Review menu and the conversation comment; a disabled Review says why.
    fn review(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let requests = self.requests.read(cx);
        let state = requests.state().cloned();
        let failed = requests.error().map(str::to_owned);
        let short = short(state.as_ref(), cx);
        let trigger = action_button("ade-review-actions-trigger")
            .variant(ButtonVariant::Title)
            .label(t(cx, common::REVIEW_LABEL, &[]));
        let off = match state.as_ref().map(|s| s.kind.as_str()) {
            Some("none") => Some(t(
                cx,
                space::ADE_REVIEW_ACTIONS_NONE_HINT,
                &[("short", Arg::Text(short.clone()))],
            )),
            Some("unavailable") => Some(
                state
                    .as_ref()
                    .and_then(|s| s.status.as_ref())
                    .map(|status| status.reason.clone())
                    .unwrap_or_default(),
            ),
            None => failed.map(|reason| {
                t(
                    cx,
                    space::ADE_REVIEW_ACTIONS_STATE_FAILED_HINT,
                    &[("reason", Arg::Text(reason))],
                )
            }),
            Some(_) => None,
        };
        if let Some(why) = off {
            return vec![
                trigger
                    .disabled(true)
                    .tooltip(tooltip_card(why))
                    .into_any_element(),
            ];
        }
        let Some(state) = state.filter(|state| state.kind == "ok") else {
            return Vec::new();
        };
        let menu = cx.listener(|this, (): &(), window, cx| this.open_menu(window, cx));
        let conversation = cx.listener(|this, (): &(), window, cx| {
            this.open_dialog(Mode::Conversation, window, cx);
        });
        let label = t(
            cx,
            space::ADE_REVIEW_ACTIONS_CONVERSATION_LABEL,
            &[("short", Arg::Text(short.clone()))],
        );
        let mut row: Vec<AnyElement> = self.status(state.number, short, cx).into_iter().collect();
        row.push(
            trigger
                .content(icon("chevron-down"))
                .on_press(move |window, cx| menu(&(), window, cx))
                .into_any_element(),
        );
        row.push(
            action_button("ade-review-cr-comment")
                .variant(ButtonVariant::Title)
                .icon("comment")
                .label(label)
                .on_press(move |window, cx| conversation(&(), window, cx))
                .into_any_element(),
        );
        row
    }

    fn open_files(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        self.error = SharedString::default();
        let args = FilesWindowArgs {
            branch_id: self.branch_id.clone(),
            ..FilesWindowArgs::default()
        };
        let call = client::call(ADE_TASK_SERVICE_OPEN_FILES_WINDOW, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.opening = false;
                if let Err(error) = answer {
                    this.error = error.to_string().into();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for Actions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let press = cx.listener(|this, (): &(), _, cx| this.open_files(cx));
        let files = action_button("ade-review-open-files")
            .variant(ButtonVariant::Title)
            .icon("files")
            .label(t(cx, common::MODULE_FILES_LABEL, &[]))
            .tooltip(tooltip_card(t(
                cx,
                space::ADE_REVIEW_ACTIONS_FILES_TOOLTIP,
                &[],
            )))
            .pending(self.opening)
            .on_press(move |window, cx| press(&(), window, cx));
        let review = self.review(cx);
        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2));
        if !self.error.is_empty() {
            row = row.child(mark(
                "ade-review-open-files-error",
                div()
                    .max_w(px(256.0))
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::ERROR.hsla())
                    .child(text(self.error.clone())),
            ));
        }
        mark("ade-review-actions", row.child(files).children(review))
    }
}
