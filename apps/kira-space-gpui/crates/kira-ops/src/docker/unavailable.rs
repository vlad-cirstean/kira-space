//! What the panel and the main view show while the engine does not answer.

use gpui::{AnyElement, App, Entity, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::muted_sm;
use kira_ui::controls::{ButtonVariant, action_button, empty_state};
use kira_ui::layout::row;
use kira_ui::mark::{mark, text};
use kira_ui::scale::NOTE_MAX_W;
use kira_ui::scale::Space;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_wire::docker::Status;

use super::common::endpoint_chip;
use super::store::Docker;

fn retry(testid: &'static str, store: &Entity<Docker>, cx: &App) -> AnyElement {
    let retrying = store.read(cx).retrying.pending();
    let store = store.clone();
    action_button(testid)
        .pending(retrying)
        .icon("refresh")
        .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
        .variant(ButtonVariant::Toolbar)
        .on_press(move |_, cx| store.update(cx, |s, cx| s.retry(cx)))
        .into_any_element()
}

/// The side panel while not ready: connecting, or unavailable with a retry.
pub(super) fn connection_state(store: &Entity<Docker>, cx: &App) -> AnyElement {
    let state = if store.read(cx).status(cx).is_none() {
        empty_state(t(cx, common::CONNECTING_LOADING, &[]))
            .loading(true)
            .fill(true)
            .into_any_element()
    } else {
        empty_state(t(cx, docker::PANEL_UNAVAILABLE_TITLE, &[]))
            .icon("debug-disconnect")
            .description(t(cx, docker::PANEL_UNAVAILABLE_DESCRIPTION, &[]))
            .fill(true)
            .child(retry("docker-panel-retry", store, cx))
            .into_any_element()
    };
    mark("docker-panel-unavailable", div().size_full().child(state)).into_any_element()
}

/// Why the engine is out of reach and what to do about it.
pub(super) fn unavailable_state(store: &Entity<Docker>, status: &Status, cx: &App) -> AnyElement {
    let (title, hint) = match status.reason.as_str() {
        "not-installed" => (
            docker::UNAVAILABLE_NOT_INSTALLED_TITLE,
            t(
                cx,
                docker::UNAVAILABLE_NOT_INSTALLED_HINT,
                &[("engines", "Docker Desktop, Colima or Podman".into())],
            ),
        ),
        "daemon-down" => (
            docker::UNAVAILABLE_DAEMON_DOWN_TITLE,
            t(cx, docker::UNAVAILABLE_DAEMON_DOWN_HINT, &[]),
        ),
        "permission-denied" => (
            docker::UNAVAILABLE_PERMISSION_DENIED_TITLE,
            t(cx, docker::UNAVAILABLE_PERMISSION_DENIED_HINT, &[]),
        ),
        "unreachable" => (
            docker::UNAVAILABLE_UNREACHABLE_TITLE,
            t(
                cx,
                docker::UNAVAILABLE_UNREACHABLE_HINT,
                &[("env", "DOCKER_HOST".into())],
            ),
        ),
        "tls" => (
            docker::UNAVAILABLE_TLS_TITLE,
            t(
                cx,
                docker::UNAVAILABLE_TLS_HINT,
                &[("env", "DOCKER_CERT_PATH".into())],
            ),
        ),
        _ => (
            docker::UNAVAILABLE_ERROR_TITLE,
            t(cx, docker::UNAVAILABLE_ERROR_HINT, &[]),
        ),
    };
    let line = |value: String| muted_sm(value).max_w(px(NOTE_MAX_W));
    let mut state = empty_state(t(cx, title, &[]))
        .icon("debug-disconnect")
        .description(hint)
        .fill(true)
        .child(mark(
            "docker-unavailable-endpoint",
            // The web's `Identifier`: data font, the empty state's own size and ink.
            div()
                .font_data()
                .text_scale(TextSize::Md)
                .text_color(colours::FG.hsla())
                .child(text(status.endpoint.host.clone())),
        ));
    if !status.message.is_empty() {
        state = state.child(line(status.message.clone()));
    }
    let actions = row(Space::S3)
        .child(retry("docker-retry", store, cx))
        .child(endpoint_chip(store, cx));
    let state = state
        .child(actions)
        .child(line(t(cx, docker::UNAVAILABLE_RECHECK_HINT, &[])));
    mark("docker-unavailable", div().size_full().child(state))
        .data("slot", "empty-state")
        .into_any_element()
}
