//! The remote hosts: one pushed list for every badge, row and indicator, and how a state reads.

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, div, px,
};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::error::error_text;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::controls::{AlertVariant, Tone, alert, badge, status_dot};
use kira_ui::overlay::{DelayedTooltip as _, tooltip_card, tooltip_of};
use kira_ui::scale::HOST_BADGE_MAX_W;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::{mark, text};
use kira_wire::bridge::{HOSTS_SERVICE_LIST, HostView};
use kira_wire::channels::HOSTS_CHANGED;

use crate::stores::Shared;
use crate::text::t;

pub struct HostList {
    hosts: Hydrated<Vec<HostView>>,
    _changes: Subscription,
}

impl HostList {
    pub fn shared(cx: &mut App) -> Entity<Self> {
        Shared::get_or_new(cx, Self::new)
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let hosts = hydrate(HOSTS_CHANGED, HOSTS_SERVICE_LIST, [], cx);
        let _changes = hosts.observe(cx);
        Self { hosts, _changes }
    }

    pub fn all<'a>(&'a self, cx: &'a App) -> &'a [HostView] {
        self.hosts.state(cx).value.as_deref().unwrap_or_default()
    }

    /// Whether the list has been read, so an empty one means no hosts.
    pub fn loaded(&self, cx: &App) -> bool {
        self.hosts.state(cx).value.is_some()
    }

    pub fn error(&self, cx: &App) -> Option<String> {
        self.hosts.state(cx).error.as_ref().map(error_text)
    }

    pub fn get<'a>(&'a self, id: &str, cx: &'a App) -> Option<&'a HostView> {
        self.all(cx).iter().find(|host| host.id == id)
    }
}

/// The states from the worst down: a summary shows the first one present.
const WORST: [&str; 8] = [
    "error",
    "offline",
    "reconnecting",
    "starting",
    "building",
    "connected",
    "stopped",
    "absent",
];

pub fn worst_state(hosts: &[HostView]) -> &'static str {
    WORST
        .into_iter()
        .find(|state| hosts.iter().any(|host| host.state == *state))
        .unwrap_or("absent")
}

pub fn state_label(state: &str) -> Message {
    match state {
        "building" => space::HOSTS_STATE_BUILDING_STATUS,
        "stopped" => space::HOSTS_STATE_STOPPED_STATUS,
        "starting" => space::HOSTS_STATE_STARTING_STATUS,
        "connected" => space::HOSTS_STATE_CONNECTED_STATUS,
        "reconnecting" => space::HOSTS_STATE_RECONNECTING_STATUS,
        "offline" => space::HOSTS_STATE_OFFLINE_STATUS,
        "error" => space::HOSTS_STATE_ERROR_STATUS,
        _ => space::HOSTS_STATE_ABSENT_STATUS,
    }
}

/// A state's dot: connected green, in flight or lost link amber and pulsing, fault red, else grey.
pub fn state_dot(state: &str, cx: &App) -> impl gpui::IntoElement + use<> {
    let (tone, pulse) = match state {
        "connected" => (Tone::Ok, false),
        "building" | "starting" | "reconnecting" => (Tone::Warn, true),
        "error" => (Tone::Error, false),
        _ => (Tone::Muted, false),
    };
    let label = SharedString::from(t(cx, state_label(state), &[]));
    status_dot(tone, pulse, Some(label)).data("host-state", state.to_owned())
}

/// The strip over a host task's agent or run while the host link is down; `None` while it is up.
pub fn offline_banner(host_id: &str, cx: &mut App) -> Option<gpui::AnyElement> {
    let list = HostList::shared(cx);
    let host = list.read(cx).get(host_id, cx)?;
    let message = match host.state.as_str() {
        "offline" => space::HOSTS_BANNER_OFFLINE_HINT,
        "reconnecting" => space::HOSTS_BANNER_RECONNECTING_HINT,
        _ => return None,
    };
    let state = host.state.clone();
    let args = [("name", host.name.as_str().into())];
    let line = t(cx, message, &args);
    let banner = alert(AlertVariant::Warn).strip(true).child(text(line));
    Some(
        mark("host-offline-banner", div().flex_none().child(banner))
            .data("host-state", state)
            .into_any_element(),
    )
}

/// The strip on the git and file panes of a host task: they read the desktop's copy.
pub fn pane_notice(host_id: &str, cx: &mut App) -> gpui::AnyElement {
    let list = HostList::shared(cx);
    let host = list.read(cx).get(host_id, cx);
    let down = host.is_some_and(|h| matches!(h.state.as_str(), "offline" | "reconnecting"));
    let name = host.map_or_else(
        || t(cx, common::PRODUCT_DOCKER_LABEL, &[]),
        |h| h.name.clone(),
    );
    let message = if down {
        space::HOSTS_PANE_OFFLINE_HINT
    } else {
        space::HOSTS_PANE_NOTICE_HINT
    };
    let line = t(cx, message, &[("name", name.into())]);
    let notice = alert(AlertVariant::Info).strip(true).child(text(line));
    mark("host-pane-notice", div().flex_none().child(notice)).into_any_element()
}

/// Where a task runs: Local, or a Docker host with its state. `icon_only` keeps the name for the
/// tooltip.
pub fn host_badge(key: &str, host_id: &str, icon_only: bool, cx: &mut App) -> gpui::AnyElement {
    let list = HostList::shared(cx);
    let id = SharedString::from(format!("host-badge-{key}"));
    let (label, at, dot) = if host_id.is_empty() {
        let local = t(cx, common::LOCAL_LABEL, &[]);
        (local, "local".to_owned(), None)
    } else {
        let host = list.read(cx).get(host_id, cx).cloned();
        let label = host.as_ref().map_or_else(
            || t(cx, common::PRODUCT_DOCKER_LABEL, &[]),
            |h| host_label(h, cx),
        );
        let dot = host.map(|h| state_dot(&h.state, cx));
        (label, host_id.to_owned(), dot)
    };
    let words = div()
        .flex()
        .items_center()
        .gap_by(Space::S2)
        .max_w(px(HOST_BADGE_MAX_W))
        .children(dot);
    let body = if icon_only {
        let glyph = if host_id.is_empty() {
            "device-desktop"
        } else {
            "server"
        };
        let tip = tooltip_of(tooltip_card(label.clone()));
        let chip = badge(SharedString::from(format!("{id}-pill")))
            .icon(glyph)
            .child(words);
        div()
            .id(id)
            .role(Role::Image)
            .aria_label(SharedString::from(label))
            .delayed_tooltip(tip)
            .child(chip)
            .into_any_element()
    } else {
        badge(id)
            .child(words.child(div().truncate().child(text(label))))
            .into_any_element()
    };
    mark("host-badge", div().flex_none().child(body))
        .data("host", at)
        .into_any_element()
}

/// The host's name; a remote Docker host says so.
pub fn host_label(host: &HostView, cx: &App) -> String {
    if host.remote {
        let args = [("name", host.name.as_str().into())];
        t(cx, space::HOSTS_LOCATION_REMOTE_LABEL, &args)
    } else {
        host.name.clone()
    }
}
