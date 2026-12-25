//! The "Stash changes" dialog. Stashing from the toolbar takes the whole working tree.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_git_state::ops::{Ops, StashPush};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::column;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{field, form_input};
use kira_ui::overlay::dialog::{DialogSize, dialog};
use kira_ui::scale::Space;

use crate::dialogs::{closable, close_on_success, flag_box};
use crate::repo_settings::Closed;

pub(crate) struct StashDialog {
    top: bool,
    ops: Entity<Ops>,
    message: Entity<InputState>,
    include_untracked: bool,
    keep_index: bool,
    _typed: Subscription,
}

impl EventEmitter<Closed> for StashDialog {}

impl StashDialog {
    pub(crate) fn new(
        ops: Entity<Ops>,
        include_untracked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = t(cx, git::DIALOG_STASH_MESSAGE_PLACEHOLDER, &[]);
        let message = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed = cx.subscribe(&message, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            top: true,
            ops,
            message,
            include_untracked,
            keep_index: false,
            _typed: typed,
        }
    }

    /// A push that fails keeps the dialog, and its text.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let message = self.message.read(cx).value().trim().to_owned();
        let push = StashPush {
            message: (!message.is_empty()).then_some(message),
            include_untracked: self.include_untracked,
            keep_index: self.keep_index,
            paths: Vec::new(),
        };
        let done = self.ops.update(cx, |ops, cx| ops.run_stash_push(push, cx));
        close_on_success(done, cx);
    }
}

impl DialogView for StashDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for StashDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = t(cx, git::DIALOG_STASH_MESSAGE_LABEL, &[]);
        let body = column(Space::S5)
            .child(
                field(label.clone())
                    .child(form_input("stash-message-input", &self.message).label(label)),
            )
            .child(
                flag_box(
                    "stash-untracked",
                    t(
                        cx,
                        git::DIALOG_STASH_UNTRACKED_LABEL,
                        &[("flag", Arg::from("-u"))],
                    ),
                    self.include_untracked,
                    |this, on| this.include_untracked = on,
                    cx,
                )
                .code("-u"),
            )
            .child(
                flag_box(
                    "stash-keep-index",
                    t(
                        cx,
                        git::DIALOG_STASH_KEEP_INDEX_LABEL,
                        &[("flag", Arg::from("--keep-index"))],
                    ),
                    self.keep_index,
                    |this, on| this.keep_index = on,
                    cx,
                )
                .code("--keep-index"),
            );
        let submit = cx.entity().downgrade();
        closable(
            dialog(
                "stash-dialog",
                t(cx, git::TOOLBAR_STASH_TOOLTIP, &[]),
                t(cx, common::ACTION_CLOSE_LABEL, &[]),
            )
            .top(self.top)
            .size(DialogSize::Md)
            .dirty(!self.message.read(cx).value().is_empty()),
            cx,
        )
        .body(body)
        .footer(
            action_button("stash-confirm")
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .label(t(cx, git::TOOLBAR_STASH_LABEL, &[]))
                .on_press(move |_, cx| {
                    submit.update(cx, |this, cx| this.submit(cx)).ok();
                }),
        )
    }
}
