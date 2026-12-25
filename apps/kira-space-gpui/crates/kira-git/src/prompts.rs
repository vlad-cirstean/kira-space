//! The questions a running operation asks: checkout, pull and force push.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_git_state::ops::{CheckoutRoute, Ops, PostCheckoutPull};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{
    ActionButton, AlertVariant, ButtonSize, ButtonVariant, action_button, alert,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{Dialog, DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitpreflight::{CheckoutBlocker, CheckoutPreflight, PullPreflight};

use crate::force_push::ForcePushDialog;
use crate::view::RepoGraphView;

/// The first of these explains the rest.
const HEADLINE_ORDER: [&str; 4] = [
    "inProgressOperation",
    "worktreeConflict",
    "blockedByUntracked",
    "blockedByTracked",
];
const PATHS_MAX_H: f32 = 160.0;

fn headline(preflight: &CheckoutPreflight) -> Option<&CheckoutBlocker> {
    HEADLINE_ORDER
        .iter()
        .find_map(|kind| preflight.blockers.iter().find(|b| b.kind == *kind))
}

fn paths(paths: &[String]) -> AnyElement {
    let rows = paths.iter().map(|path| div().child(text(path.clone())));
    div()
        .id("checkout-paths")
        .flex()
        .flex_col()
        .max_h(px(PATHS_MAX_H))
        .overflow_y_scroll()
        .pl(px(lengths::S_3))
        .children(rows)
        .thumbs()
        .into_any_element()
}

fn body(preflight: &CheckoutPreflight, cx: &App) -> Vec<AnyElement> {
    let Some(blocker) = headline(preflight) else {
        return Vec::new();
    };
    let say =
        |message, args: &[(&str, Arg)]| div().child(text(t(cx, message, args))).into_any_element();
    match blocker.kind.as_str() {
        "inProgressOperation" => vec![say(git::COMMON_OPERATION_IN_PROGRESS_BODY, &[])],
        "worktreeConflict" => vec![say(
            git::DIALOG_CHECKOUT_WORKTREE_CONFLICT_BODY,
            &[
                ("branch", Arg::from(blocker.branch.as_str())),
                ("path", Arg::from(blocker.worktree_path.as_str())),
            ],
        )],
        "blockedByUntracked" => vec![
            say(git::DIALOG_CHECKOUT_UNTRACKED_BODY, &[]),
            paths(&blocker.paths),
            say(git::DIALOG_CHECKOUT_UNTRACKED_HINT, &[]),
        ],
        _ => {
            let mut out = vec![
                say(git::DIALOG_CHECKOUT_LOCAL_CHANGES_BODY, &[]),
                paths(&blocker.paths),
            ];
            if preflight.routes.iter().any(|r| r == "discard") {
                let mut hint = t(cx, git::DIALOG_CHECKOUT_DISCARD_HINT, &[]);
                if preflight.routes.iter().any(|r| r == "stashAndCarry") {
                    hint.push(' ');
                    hint.push_str(&t(cx, git::DIALOG_CHECKOUT_STASH_INSTEAD_HINT, &[]));
                }
                out.push(
                    div()
                        .text_color(colours::WARN.hsla())
                        .child(text(hint))
                        .into_any_element(),
                );
            }
            out
        }
    }
}

fn checkout_dialog(ops: &Entity<Ops>, preflight: &CheckoutPreflight, cx: &App) -> Dialog {
    let closed = ops.clone();
    let mut view = dialog(
        "checkout-dialog",
        t(
            cx,
            git::DIALOG_CHECKOUT_TITLE,
            &[("name", Arg::from(preflight.target.name.as_str()))],
        ),
        t(cx, common::ACTION_CLOSE_LABEL, &[]),
    )
    .size(DialogSize::Md)
    .on_close(move |_, cx| closed.update(cx, |ops, cx| ops.resolve_checkout(None, cx)));
    for part in body(preflight, cx) {
        view = view.body(part);
    }
    let has = |route: &str| preflight.routes.iter().any(|r| r == route);
    let stash = has("stashAndCarry");
    let routes = [
        (
            has("discard"),
            "checkout-discard",
            git::DIALOG_CHECKOUT_DISCARD_AND_CHECK_OUT_CONFIRM,
            if stash {
                ButtonVariant::Dialog
            } else {
                ButtonVariant::DialogDanger
            },
            CheckoutRoute::Discard,
        ),
        (
            stash,
            "checkout-stash",
            git::DIALOG_CHECKOUT_STASH_AND_CHECK_OUT_CONFIRM,
            ButtonVariant::DialogPrimary,
            CheckoutRoute::StashAndCarry,
        ),
    ];
    for (offered, testid, label, variant, route) in routes {
        if !offered {
            continue;
        }
        let ops = ops.clone();
        view = view.footer(
            action_button(testid)
                .variant(variant)
                .size(ButtonSize::KiraLg)
                .label(t(cx, label, &[]))
                .on_press(move |_, cx| {
                    ops.update(cx, |ops, cx| ops.resolve_checkout(Some(route), cx));
                }),
        );
    }
    view
}

fn pull_dialog(ops: &Entity<Ops>, pending: &PostCheckoutPull, cx: &App) -> Dialog {
    let (closed, pulled) = (ops.clone(), ops.clone());
    let message = t(
        cx,
        git::DIALOG_POST_CHECKOUT_PULL_CONFIRM_BODY,
        &[
            ("branch", Arg::from(pending.branch.as_str())),
            ("count", Arg::from(pending.behind)),
            ("upstream", Arg::from(pending.upstream_short_name.as_str())),
        ],
    );
    question(
        "post-checkout-pull-dialog",
        t(cx, git::DIALOG_POST_CHECKOUT_PULL_CONFIRM_TITLE, &[]),
        cx,
    )
    .on_close(move |_, cx| {
        closed.update(cx, |ops, cx| ops.resolve_post_checkout_pull(false, cx));
    })
    .body(mark("post-checkout-pull-body", div().child(text(message))))
    .footer(
        primary("post-checkout-pull-now")
            .label(t(cx, git::DIALOG_POST_CHECKOUT_PULL_CONFIRM_CONFIRM, &[]))
            .on_press(move |_, cx| {
                pulled.update(cx, |ops, cx| ops.resolve_post_checkout_pull(true, cx));
            }),
    )
}

/// A small dialog that asks before an operation goes on.
fn question(testid: &'static str, title: String, cx: &App) -> Dialog {
    dialog(testid, title, t(cx, common::ACTION_CLOSE_LABEL, &[])).size(DialogSize::Sm)
}

/// The footer button that goes ahead.
fn primary(id: &'static str) -> ActionButton {
    action_button(id)
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::KiraLg)
}

/// A pull that would rewrite history over local changes.
fn blocked_pull_dialog(ops: &Entity<Ops>, pending: &PullPreflight, cx: &App) -> Dialog {
    let (closed, carried) = (ops.clone(), ops.clone());
    let strategy = [("strategy", Arg::from(pending.strategy.0.as_ref()))];
    let body = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .child(text(t(cx, git::DIALOG_PULL_BODY, &strategy)))
        .child(alert(AlertVariant::Warn).child(text(t(cx, git::DIALOG_PULL_STASH_HINT, &[]))));
    question("pull-dialog", t(cx, git::DIALOG_PULL_TITLE, &[]), cx)
        .on_close(move |_, cx| {
            closed.update(cx, |ops, cx| ops.resolve_pull(false, cx));
        })
        .body(body)
        .footer(
            primary("pull-stash-and-carry")
                .label(t(cx, git::DIALOG_PULL_STASH_AND_PULL_CONFIRM, &[]))
                .on_press(move |_, cx| {
                    carried.update(cx, |ops, cx| ops.resolve_pull(true, cx));
                }),
        )
}

impl RepoGraphView {
    /// The dialog of the question the running operation waits on.
    pub(crate) fn prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ops = self.session.read(cx).ops.clone();
        let asked = ops.read(cx);
        let force = asked.pending_force_push().cloned();
        match force {
            None => self.force_dialog = None,
            Some(pending) => {
                let ops = ops.clone();
                let view = self.force_dialog.get_or_insert_with(|| {
                    cx.new(|cx| ForcePushDialog::new(ops, pending, window, cx))
                });
                return Some(view.clone().into_any_element());
            }
        }
        let asked = ops.read(cx);
        let asked = if let Some(preflight) = asked.pending_checkout() {
            checkout_dialog(&ops, preflight, cx)
        } else if let Some(pending) = asked.pending_pull() {
            blocked_pull_dialog(&ops, pending, cx)
        } else {
            pull_dialog(&ops, asked.pending_post_checkout_pull()?, cx)
        };
        Some(asked.into_any_element())
    }
}
