//! The window's Docker dialog: the confirmation before a container is recreated.

use gpui::{App, Empty, Entity, Render, Subscription};
use kira_core::slices::SliceWindow;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::text;
use kira_ui::overlay::{DialogSize, dialog};
use kira_wire::docker::EditSpec;

use super::common::section;
use super::edit_diff::Change;
use super::edit_parts::prelude::*;
use super::edit_view::pending_summary;
use super::restore::RestoreForm;
use super::store::Docker;

pub struct DockerHost {
    pub(super) store: Entity<Docker>,
    pub(super) restore: RestoreForm,
    layers: HostLayers,
    slot: LayerSlot,
    _subscriptions: [Subscription; 2],
}

fn bullet(testid: &'static str, line: String) -> AnyElement {
    mark(testid, div().child(text(format!("\u{2022} {line}")))).into_any_element()
}

fn list(testid: &'static str, title: String, lines: Vec<AnyElement>) -> AnyElement {
    let body = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .children(lines);
    mark(testid, div().child(section(title, body))).into_any_element()
}

fn body(spec: &EditSpec, changes: &[Change], cx: &App) -> gpui::Div {
    let mut lost = vec![bullet(
        "docker-edit-lost-layer",
        t(cx, docker::DIALOG_RECREATE_CONFIRM_LOST_LAYER_BODY, &[]),
    )];
    lost.extend(spec.anonymous_volumes.iter().map(|v| {
        bullet(
            "docker-edit-lost-volume",
            t(
                cx,
                docker::DIALOG_RECREATE_CONFIRM_LOST_VOLUME_BODY,
                &[
                    ("name", v.name.clone().into()),
                    ("destination", v.destination.clone().into()),
                ],
            ),
        )
    }));
    for message in [
        docker::DIALOG_RECREATE_CONFIRM_LOST_LOGS_BODY,
        docker::DIALOG_RECREATE_CONFIRM_LOST_ID_BODY,
    ] {
        lost.push(bullet("docker-edit-lost-item", t(cx, message, &[])));
    }
    let mut kept = vec![bullet(
        "docker-edit-kept-item",
        t(cx, docker::DIALOG_RECREATE_CONFIRM_KEPT_BASE_BODY, &[]),
    )];
    if !spec.preserved.is_empty() {
        let items = [("items", spec.preserved.join(", ").into())];
        kept.push(bullet(
            "docker-edit-kept-item",
            t(cx, docker::DIALOG_RECREATE_CONFIRM_KEPT_MORE_BODY, &items),
        ));
    }
    let after = if spec.state == "running" {
        docker::DIALOG_RECREATE_CONFIRM_RESTARTS_BODY
    } else {
        docker::DIALOG_RECREATE_CONFIRM_STAYS_STOPPED_BODY
    };
    kept.push(bullet("docker-edit-kept-item", t(cx, after, &[])));

    let mut out = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_3))
        .child(text(t(cx, docker::DIALOG_RECREATE_CONFIRM_BODY, &[])))
        .child(pending_summary(changes, cx))
        .child(list(
            "docker-edit-lost",
            t(cx, docker::DIALOG_RECREATE_CONFIRM_LOST_TITLE, &[]),
            lost,
        ))
        .child(list(
            "docker-edit-kept",
            t(cx, docker::DIALOG_RECREATE_CONFIRM_KEPT_TITLE, &[]),
            kept,
        ));
    if !spec.dependents.is_empty() {
        let names = [("names", spec.dependents.join(", ").into())];
        let line = t(cx, docker::DIALOG_RECREATE_CONFIRM_DEPENDENTS_BODY, &names);
        out = out.child(mark(
            "docker-edit-dependents",
            div().child(alert(AlertVariant::Warn).child(text(line))),
        ));
    }
    if spec.origin == "compose" {
        let params = [
            ("tool", "Compose".into()),
            ("name", spec.origin_name.clone().into()),
        ];
        let line = t(cx, docker::DIALOG_RECREATE_CONFIRM_COMPOSE_BODY, &params);
        out = out.child(mark(
            "docker-edit-compose",
            div().child(alert(AlertVariant::Info).child(text(line))),
        ));
    }
    out
}

impl DockerHost {
    pub fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Docker::of(&win.key, &win.stores.mode, cx);
        let subscription = cx.observe_in(&store, window, |host, store, window, cx| {
            let docker = store.read(cx);
            let restoring = docker.reviewing && docker.restore_offer(cx).is_some();
            let open = docker.edits.confirming.is_some() || restoring;
            host.layers.sync(&mut host.slot, open, window, cx);
            cx.notify();
        });
        let shown = window.is_visible();
        store.update(cx, |store, cx| store.set_shown(shown, cx));
        let visibility = cx.observe_window_visibility(window, |host, visibility, _, cx| {
            let shown = visibility.is_visible();
            host.store
                .update(cx, |store, cx| store.set_shown(shown, cx));
        });
        Self {
            store,
            restore: RestoreForm::default(),
            layers: HostLayers::of(window, cx),
            slot: LayerSlot::default(),
            _subscriptions: [subscription, visibility],
        }
    }
}

impl Render for DockerHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let draft = store
            .edits
            .confirming
            .as_ref()
            .and_then(|id| store.edits.drafts.get(id));
        let Some(draft) = draft else {
            let reviewing = store.reviewing;
            return reviewing
                .then(|| self.restore_sheet(cx))
                .flatten()
                .unwrap_or_else(|| Empty.into_any_element());
        };
        let changes = draft.changes(cx);
        let content = body(&draft.base, &changes, cx);
        let (close, confirm) = (self.store.clone(), self.store.clone());
        dialog(
            "docker-edit-dialog",
            t(cx, docker::DIALOG_RECREATE_CONFIRM_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("docker-edit-close")
        .size(DialogSize::Lg)
        .destructive(true)
        .top(self.layers.is_top(&self.slot, cx))
        .on_close(move |_, cx| {
            close.update(cx, |s, cx| s.confirm_recreate(None, cx));
        })
        .body(content)
        .footer(
            action_button("docker-edit-confirm")
                .label(t(cx, docker::DIALOG_RECREATE_CONFIRM_CONFIRM, &[]))
                .variant(ButtonVariant::DialogDanger)
                .size(ButtonSize::KiraLg)
                .on_press(move |_, cx| {
                    confirm.update(cx, |s, cx| s.recreate_confirmed(cx));
                }),
        )
        .into_any_element()
    }
}
