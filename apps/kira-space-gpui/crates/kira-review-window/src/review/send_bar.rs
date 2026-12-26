//! Send puts the open comments in the orchestrator's mailbox; Approve tells it the branch is
//! good; Copy puts the message on the clipboard and sends nothing.

use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div,
};
use kira_core::announce::announce;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::work::review_pane::ReviewPane;
use kira_git_state::review_repaint::{Repaint, ReviewRepaint};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::hub;
use kira_ui::controls::{ButtonVariant, action_button, error_alert};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;
use kira_wire::adewire::{BranchArgs, ForwardReviewArgs, ReviewWindowTarget};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_FORWARD_REVIEW_COMMENTS, ADE_TASK_SERVICE_REVIEW_FORWARD_TEXT,
};
use kira_wire::channels::ADETASK_REVIEW;

/// How long the copy button says it copied.
const COPIED: Duration = Duration::from_millis(1500);

pub(crate) struct SendBar {
    target: ReviewWindowTarget,
    /// Owns the comment list, shared with the files pane.
    pane: Rc<dyn ReviewPane>,
    sending: bool,
    copying: bool,
    copied: bool,
    error: SharedString,
    clear_copied: Debounce<Self>,
    _subscriptions: [Subscription; 3],
}

impl SendBar {
    pub(crate) fn new(
        target: ReviewWindowTarget,
        pane: Rc<dyn ReviewPane>,
        cx: &mut Context<Self>,
    ) -> Self {
        let me = cx.weak_entity();
        // Agent replies, restores and other windows' writes arrive as review events.
        let pushed = hub::subscribe(ADETASK_REVIEW, cx, move |push, cx| {
            let Ok(event) = &push.payload else {
                return;
            };
            me.update(cx, |this: &mut Self, cx| {
                let named = event.git_repo_id == this.target.git_repo_id
                    && event.branch == this.target.branch;
                if named || event.branch_id == this.target.branch_id {
                    this.repaint(cx);
                }
            })
            .ok();
        });
        let bus = ReviewRepaint::bus(cx);
        let repainted = cx.subscribe(&bus, |this: &mut Self, _, repaint: &Repaint, cx| {
            if let Repaint::Comments { repo_id, branch } = repaint
                && *repo_id == this.target.git_repo_id
                && *branch == this.target.branch
            {
                this.pane.reload_comments(cx);
            }
        });
        let me = cx.weak_entity();
        let listed = pane.on_comments(
            Box::new(move |cx| {
                me.update(cx, |_, cx| cx.notify()).ok();
            }),
            cx,
        );
        Self {
            target,
            pane,
            sending: false,
            copying: false,
            copied: false,
            error: SharedString::default(),
            clear_copied: Debounce::new(COPIED),
            _subscriptions: [pushed, repainted, listed],
        }
    }

    fn repaint(&self, cx: &mut Context<Self>) {
        let repaint = Repaint::Comments {
            repo_id: self.target.git_repo_id.clone(),
            branch: self.target.branch.clone(),
        };
        ReviewRepaint::emit(repaint, cx);
    }

    fn send(&mut self, approve: bool, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        self.sending = true;
        self.error = SharedString::default();
        let args = ForwardReviewArgs {
            branch_id: self.target.branch_id.clone(),
            approve,
        };
        let call = client::call(ADE_TASK_SERVICE_FORWARD_REVIEW_COMMENTS, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.sending = false;
                match answer {
                    Ok(_) => this.repaint(cx),
                    Err(error) => {
                        this.error = error.to_string().into();
                        this.pane.reload_comments(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if self.copying {
            return;
        }
        self.copying = true;
        self.error = SharedString::default();
        let args = BranchArgs {
            branch_id: self.target.branch_id.clone(),
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_FORWARD_TEXT, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.copying = false;
                match answer {
                    Ok(message) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(message.text));
                        announce(t(cx, common::COPY_COPIED_ANNOUNCE, &[]), cx);
                        this.copied = true;
                        this.clear_copied.call(cx, |this, cx| {
                            this.copied = false;
                            cx.notify();
                        });
                    }
                    Err(error) => this.error = error.to_string().into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for SendBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.pane.open_comments(cx);
        let none = count == 0;
        let send = cx.listener(|this, approve: &bool, _, cx| this.send(*approve, cx));
        let approve = cx.listener(|this, approve: &bool, _, cx| this.send(*approve, cx));
        let copy = cx.listener(|this, (): &(), _, cx| this.copy(cx));
        let mut forward = action_button("ade-review-forward")
            .variant(ButtonVariant::Toolbar)
            .icon("comment-discussion")
            .label(t(
                cx,
                space::ADE_REVIEW_FORWARD_LABEL,
                &[(
                    "count",
                    Arg::Count(i64::try_from(count).unwrap_or(i64::MAX)),
                )],
            ))
            .pending(self.sending)
            .disabled(none)
            .on_press(move |window, cx| send(&false, window, cx));
        if none {
            forward = forward.tooltip(tooltip_card(t(
                cx,
                space::ADE_REVIEW_FORWARD_NONE_TOOLTIP,
                &[],
            )));
        }
        let copy_label = if self.copied {
            common::COPY_COPIED_ANNOUNCE
        } else {
            common::ACTION_COPY_LABEL
        };
        let copy_tooltip = if none {
            space::ADE_REVIEW_COPY_NONE_TOOLTIP
        } else {
            space::ADE_REVIEW_COPY_TOOLTIP
        };
        let buttons = row(Space::S4)
            .pad_x(Space::S4)
            .pad_y(Space::S3)
            .child(forward)
            .child(
                action_button("ade-review-approve")
                    .variant(ButtonVariant::Toolbar)
                    .icon("pass")
                    .label(t(cx, common::ACTION_APPROVE_LABEL, &[]))
                    .tooltip(tooltip_card(t(cx, space::ADE_REVIEW_APPROVE_TOOLTIP, &[])))
                    .pending(self.sending)
                    .on_press(move |window, cx| approve(&true, window, cx)),
            )
            .child(
                action_button("ade-review-copy")
                    .variant(ButtonVariant::Toolbar)
                    .icon(if self.copied { "check" } else { "copy" })
                    .label(t(cx, copy_label, &[]))
                    .tooltip(tooltip_card(t(cx, copy_tooltip, &[])))
                    .pending(self.copying)
                    .disabled(none)
                    .on_press(move |window, cx| copy(&(), window, cx)),
            );
        let failure = (!self.error.is_empty()).then(|| {
            div()
                .pad_x(Space::S4)
                .pb(Space::S3.px())
                .children(error_alert(
                    "ade-review-send-error",
                    Some(self.error.clone()),
                ))
        });
        mark(
            "ade-review-forward-bar",
            div().flex_none().child(buttons).children(failure),
        )
    }
}
