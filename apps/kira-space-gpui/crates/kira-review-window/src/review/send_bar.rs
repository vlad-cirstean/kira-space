//! Send puts the open comments in the orchestrator's mailbox; Approve tells it the branch is
//! good; Copy puts the message on the clipboard and sends nothing.

use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div,
};
use kira_core::announce;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::text::t;
use kira_core::work::review_pane::ReviewPane;
use kira_git_state::review_repaint::{Repaint, ReviewRepaint};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::hub;
use kira_ui::controls::{ButtonVariant, Copied, action_button, error_alert};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;
use kira_wire::adewire::{BranchArgs, ForwardReviewArgs, ReviewWindowTarget};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_FORWARD_REVIEW_COMMENTS, ADE_TASK_SERVICE_REVIEW_FORWARD_TEXT,
};
use kira_wire::channels::ADETASK_REVIEW;

pub(crate) struct SendBar {
    target: ReviewWindowTarget,
    /// Owns the comment list, shared with the files pane.
    pane: Rc<dyn ReviewPane>,
    sending: AsyncAction,
    copying: AsyncAction,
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
            sending: AsyncAction::default(),
            copying: AsyncAction::default(),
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
        self.copying.reset();
        let args = ForwardReviewArgs {
            branch_id: self.target.branch_id.clone(),
            approve,
        };
        // Held until the answer: the comments change whether or not the bar is still shown.
        let keep = cx.entity();
        self.sending.run(
            cx,
            |this: &mut Self| &mut this.sending,
            |cx| {
                let call = client::call(ADE_TASK_SERVICE_FORWARD_REVIEW_COMMENTS, (args,), cx);
                held(cx, call.wait(), move |answer, cx| {
                    keep.update(cx, |this, cx| match answer {
                        Ok(_) => this.repaint(cx),
                        Err(_) => this.pane.reload_comments(cx),
                    });
                })
            },
            |_, _, _| {},
        );
    }

    fn copy(&mut self, copied: Entity<Copied>, cx: &mut Context<Self>) {
        if self.copying.pending() {
            return;
        }
        self.sending.reset();
        let args = BranchArgs {
            branch_id: self.target.branch_id.clone(),
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_FORWARD_TEXT, (args,), cx);
        self.copying.run(
            cx,
            |this: &mut Self| &mut this.copying,
            |_| call.wait(),
            move |message, _, cx| {
                let said = t(cx, common::COPY_COPIED_ANNOUNCE, &[]);
                announce::copy(message.text, said, cx);
                copied.update(cx, Copied::show);
            },
        );
    }
}

impl Render for SendBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let copied = Copied::keyed("ade-review-copy", window, cx);
        let just_copied = copied.read(cx).on();
        let count = self.pane.unsent_comments(cx);
        let none = count == 0;
        let send = cx.listener(|this, approve: &bool, _, cx| this.send(*approve, cx));
        let approve = cx.listener(|this, approve: &bool, _, cx| this.send(*approve, cx));
        let copy = cx.listener(move |this, (): &(), _, cx| this.copy(copied.clone(), cx));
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
            .pending(self.sending.pending())
            .disabled(none)
            .on_press(move |window, cx| send(&false, window, cx));
        if none {
            forward = forward.tooltip(tooltip_card(t(
                cx,
                space::ADE_REVIEW_FORWARD_NONE_TOOLTIP,
                &[],
            )));
        }
        let copy_label = if just_copied {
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
                    .pending(self.sending.pending())
                    .on_press(move |window, cx| approve(&true, window, cx)),
            )
            .child(
                action_button("ade-review-copy")
                    .variant(ButtonVariant::Toolbar)
                    .icon(if just_copied { "check" } else { "copy" })
                    .label(t(cx, copy_label, &[]))
                    .tooltip(tooltip_card(t(cx, copy_tooltip, &[])))
                    .pending(self.copying.pending())
                    .disabled(none)
                    .on_press(move |window, cx| copy(&(), window, cx)),
            );
        let error = self.sending.error().or(self.copying.error());
        let error = error.map(|error| SharedString::from(error.to_owned()));
        let failure = error.map(|error| {
            div()
                .pad_x(Space::S4)
                .pb(Space::S3.px())
                .children(error_alert("ade-review-send-error", Some(error)))
        });
        mark(
            "ade-review-forward-bar",
            div().flex_none().child(buttons).children(failure),
        )
    }
}
