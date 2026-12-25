//! The question before a force push: the lease by default, a protected branch typed out, plain
//! `--force` behind its own disclosure.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::short_sha;
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_git_state::ops::{ForcePushRoute, Ops, PendingForcePush};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, disclosure,
};
use kira_ui::forms::{field, form_checkbox, form_input};
use kira_ui::mark::text;
use kira_ui::overlay::dialog::{DialogSize, dialog};
use kira_ui::tokens::lengths;

pub(crate) struct ForcePushDialog {
    top: bool,
    ops: Entity<Ops>,
    pending: PendingForcePush,
    branch: Entity<InputState>,
    plain_open: bool,
    understood: bool,
    _typed: Subscription,
}

impl ForcePushDialog {
    pub(crate) fn new(
        ops: Entity<Ops>,
        pending: PendingForcePush,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint = pending.preflight.resolved_branch.clone();
        let branch = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let typed = cx.subscribe(&branch, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            top: true,
            ops,
            pending,
            branch,
            plain_open: false,
            understood: false,
            _typed: typed,
        }
    }

    /// The upstream's branch name: what the backend's confirmation check reads.
    fn resolved(&self) -> &str {
        let resolved = &self.pending.preflight.resolved_branch;
        if resolved.is_empty() {
            &self.pending.branch
        } else {
            resolved
        }
    }

    fn route(&self, plain: bool, cx: &Context<Self>) -> Option<ForcePushRoute> {
        let typed = self.branch.read(cx).value();
        let protected = self.pending.preflight.protected_by.is_some();
        if protected && typed.as_ref() != self.resolved() {
            return None;
        }
        Some(ForcePushRoute {
            plain,
            confirm_token: protected.then(|| typed.to_string()),
        })
    }

    fn resolve(&self, route: Option<ForcePushRoute>, cx: &mut Context<Self>) {
        self.ops
            .update(cx, |ops, cx| ops.resolve_force_push(route, cx));
    }

    fn description(&self, cx: &Context<Self>) -> String {
        let preflight = &self.pending.preflight;
        let target = format!("{}/{}", self.pending.remote, self.resolved());
        let sha = preflight
            .remote_tip
            .as_deref()
            .map_or("", short_sha)
            .to_owned();
        let message = if preflight.remote_tip.is_none() {
            git::DIALOG_FORCE_PUSH_CONFIRM_BODY_NEW_BODY
        } else {
            git::DIALOG_FORCE_PUSH_CONFIRM_BODY
        };
        let mut out = t(
            cx,
            message,
            &[
                ("ref", Arg::from(target.as_str())),
                ("sha", Arg::from(sha.as_str())),
            ],
        );
        if preflight.behind > 0 {
            out.push(' ');
            out.push_str(&t(
                cx,
                git::DIALOG_FORCE_PUSH_CONFIRM_AHEAD_HINT,
                &[("count", Arg::from(preflight.behind))],
            ));
        }
        out
    }

    fn body(&self, cx: &Context<Self>) -> AnyElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(text(self.description(cx)));
        if let Some(pattern) = &self.pending.preflight.protected_by {
            let hint = t(
                cx,
                git::DIALOG_FORCE_PUSH_CONFIRM_PROTECTED_HINT,
                &[
                    ("branch", Arg::from(self.resolved())),
                    ("pattern", Arg::from(pattern.as_str())),
                ],
            );
            let label = t(cx, git::COMMON_BRANCH_NAME_LABEL, &[]);
            body = body
                .child(alert(AlertVariant::Warn).child(text(hint)))
                .child(
                    field(label.clone())
                        .child(form_input("force-push-confirm-branch", &self.branch).label(label)),
                );
        }
        let flag = [("flag", Arg::from("--force"))];
        let toggle = cx.entity().downgrade();
        let ack = cx.entity().downgrade();
        let confirm = cx.entity().downgrade();
        let ready = self.understood && self.route(true, cx).is_some();
        let plain = disclosure("force-push-plain")
            .meta(true)
            .label(t(cx, git::DIALOG_FORCE_PUSH_CONFIRM_PLAIN_LABEL, &flag))
            .open(self.plain_open)
            .on_toggle(move |open, _, cx| {
                toggle
                    .update(cx, |this, cx| {
                        this.plain_open = open;
                        cx.notify();
                    })
                    .ok();
            })
            .child(alert(AlertVariant::Warn).child(text(t(
                cx,
                git::DIALOG_FORCE_PUSH_CONFIRM_PLAIN_HINT,
                &[],
            ))))
            .child(
                form_checkbox(
                    "force-push-plain-ack",
                    t(cx, git::DIALOG_FORCE_PUSH_CONFIRM_PLAIN_ACK_LABEL, &[]),
                )
                .checked(self.understood)
                .on_change(move |checked, _, cx| {
                    ack.update(cx, |this, cx| {
                        this.understood = checked;
                        cx.notify();
                    })
                    .ok();
                }),
            )
            .child(
                div().flex().justify_end().child(
                    action_button("force-push-confirm-plain")
                        .variant(ButtonVariant::DialogDanger)
                        .size(ButtonSize::KiraLg)
                        .label(t(
                            cx,
                            git::DIALOG_FORCE_PUSH_CONFIRM_PLAIN_CONFIRM_CONFIRM,
                            &[],
                        ))
                        .disabled(!ready)
                        .on_press(move |_, cx| {
                            confirm
                                .update(cx, |this, cx| {
                                    if let Some(route) = this.route(true, cx) {
                                        this.resolve(Some(route), cx);
                                    }
                                })
                                .ok();
                        }),
                ),
            );
        body.child(plain).into_any_element()
    }
}

impl DialogView for ForcePushDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for ForcePushDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let params = [
            ("branch", Arg::from(self.pending.branch.as_str())),
            ("remote", Arg::from(self.pending.remote.as_str())),
        ];
        let closed = cx.entity().downgrade();
        let lease = cx.entity().downgrade();
        let dirty = self.understood || !self.branch.read(cx).value().is_empty();
        dialog(
            "force-push-dialog",
            t(cx, git::DIALOG_FORCE_PUSH_CONFIRM_TITLE, &params),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .top(self.top)
        .size(DialogSize::Md)
        .destructive(true)
        .dirty(dirty)
        .on_discard({
            let ops = self.ops.clone();
            crate::dialogs::ask_then(move |cx| {
                ops.update(cx, |ops, cx| ops.resolve_force_push(None, cx));
            })
        })
        .on_close(move |_, cx| {
            closed.update(cx, |this, cx| this.resolve(None, cx)).ok();
        })
        .body(self.body(cx))
        .footer(
            action_button("force-push-confirm-lease")
                .variant(ButtonVariant::DialogDanger)
                .size(ButtonSize::KiraLg)
                .label(t(cx, git::DIALOG_FORCE_PUSH_CONFIRM_CONFIRM, &[]))
                .disabled(self.route(false, cx).is_none())
                .on_press(move |_, cx| {
                    lease
                        .update(cx, |this, cx| {
                            if let Some(route) = this.route(false, cx) {
                                this.resolve(Some(route), cx);
                            }
                        })
                        .ok();
                }),
        )
    }
}
