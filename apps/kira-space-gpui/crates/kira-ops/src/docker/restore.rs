//! The containers a restart stopped: the panel's banner and the dialog that starts them again.

use gpui_component::v_flex;
use kira_ui::layout::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use std::collections::HashMap;

use gpui::{AnyElement, Context, Entity, IntoElement, ParentElement as _, Styled as _, div};
use kira_core::restore::{Confirmed, Picks, RestoreDialog, Sheet, docker_rows, restore_dialog};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, docker};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_ui::controls::sized;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::style::TextSize;
use kira_ui::tokens::colours;
use kira_wire::bridge as b;
use kira_wire::docker::{RestoreArgs, RestoreDismissArgs, RestoreState};

use super::host::DockerHost;
use super::store::Docker;

/// What the open dialog holds: forgotten when it closes.
#[derive(Default)]
pub(super) struct RestoreForm {
    picks: Picks,
    pending: bool,
    dismissing: bool,
    call_error: String,
    /// Failures of the last restore by container id.
    errors: HashMap<String, String>,
}

/// The banner over the panel while a restore is offered.
pub(super) fn restore_banner(
    store: &Entity<Docker>,
    offer: &RestoreState,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let count = |n: usize| Arg::Count(i64::try_from(n).unwrap_or(i64::MAX));
    let words = t(
        cx,
        docker::RESTORE_BANNER_BODY,
        &[("count", count(offer.items.len()))],
    );
    let starting = offer.items.iter().filter(|i| i.status == "waiting").count();
    let mut lines = v_flex()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(words));
    if starting > 0 {
        let words = t(
            cx,
            docker::RESTORE_BANNER_STARTING_STATUS,
            &[("count", count(starting))],
        );
        lines = lines.child(mark("docker-restore-starting", sized(TextSize::Sm, words)));
    }
    let store = store.clone();
    let review = action_button("docker-restore-review")
        .label(t(cx, docker::RESTORE_BANNER_REVIEW_LABEL, &[]))
        .variant(ButtonVariant::Dialog)
        .size(ButtonSize::Kira)
        .on_press(move |_, cx| {
            store.update(cx, |s, cx| s.review_restore(true, cx));
        });
    let row = row(Space::S3)
        .flex_wrap()
        .child(
            mark(
                "docker-restore-text",
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(Width::W48.px())
                    .child(lines),
            )
            .data("slot", "alert-description"),
        )
        .child(div().flex_none().ml_auto().child(review));
    mark(
        "docker-restore-banner",
        div()
            .flex_none()
            .child(alert(AlertVariant::Info).strip(true).child(row.flex_1())),
    )
}

impl DockerHost {
    /// The dialog, while it is asked for and a restore is still offered.
    pub(super) fn restore_sheet(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let store = self.store.read(cx);
        let offer = store.restore_offer(cx)?.clone();
        let rows = docker_rows(&offer, &self.restore.errors, "", cx);
        let sheet = Sheet {
            title: t(cx, docker::RESTORE_DIALOG_TITLE, &[]),
            description: t(cx, docker::RESTORE_DIALOG_DESCRIPTION, &[]),
            dismiss_label: Some(t(cx, common::ACTION_DONT_RESTORE_LABEL, &[])),
            dismissing: self.restore.dismissing,
            rows: &rows,
            pending: self.restore.pending,
            unasked: false,
            call_error: &self.restore.call_error,
        };
        Some(restore_dialog(self, sheet, cx))
    }

    /// Reads the offer and the lists again after a call that changed them.
    fn settle_restore(cx: &mut Context<Self>) {
        client::invalidate(&Prefix::service("DockerService"), cx);
    }

    fn close_restore(&mut self, cx: &mut Context<Self>) {
        self.restore = RestoreForm::default();
        self.store.update(cx, |s, cx| s.review_restore(false, cx));
    }
}

impl RestoreDialog for DockerHost {
    kira_core::picks_field!(restore.picks);

    fn confirm(&mut self, choice: Confirmed, cx: &mut Context<Self>) {
        let Some(offer) = self.store.read(cx).restore_offer(cx).cloned() else {
            return;
        };
        if self.restore.pending {
            return;
        }
        // A project row stands for all its containers.
        let ids = docker_rows(&offer, &self.restore.errors, "", cx)
            .into_iter()
            .filter(|row| choice.ids.contains(&row.id))
            .flat_map(|row| {
                if row.members.is_empty() {
                    vec![row.id]
                } else {
                    row.members.into_iter().map(|m| m.0).collect()
                }
            })
            .collect();
        self.restore.pending = true;
        self.restore.call_error.clear();
        self.restore.errors.clear();
        cx.notify();
        let args = RestoreArgs {
            engine_id: offer.engine_id,
            ids,
        };
        let call = client::call(b::DOCKER_SERVICE_RESTORE_CONTAINERS, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.restore.pending = false;
                Self::settle_restore(cx);
                match answer {
                    Ok(result) => {
                        let failed = result.items.into_iter().filter(|i| !i.ok);
                        this.restore.errors.extend(failed.map(|i| (i.id, i.error)));
                        if this.restore.errors.is_empty() {
                            this.close_restore(cx);
                        }
                    }
                    Err(error) => this.restore.call_error = error_text(&error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.close_restore(cx);
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.store.read(cx).restore_offer(cx) else {
            return;
        };
        let args = RestoreDismissArgs {
            engine_id: offer.engine_id.clone(),
        };
        self.restore.dismissing = true;
        self.restore.call_error.clear();
        cx.notify();
        let call = client::call(b::DOCKER_SERVICE_RESTORE_DISMISS, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.restore.dismissing = false;
                Self::settle_restore(cx);
                match answer {
                    Ok(()) => this.close_restore(cx),
                    Err(error) => this.restore.call_error = error_text(&error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
