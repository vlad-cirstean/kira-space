//! The remote hosts: one pushed list for every badge, row and indicator, and how a state reads.

use gpui::{
    App, Context, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Subscription, div,
};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::space;
use kira_query::error::error_text;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::controls::{AlertVariant, Tone, alert, status_dot};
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
pub fn state_dot(state: &str, cx: &App) -> impl gpui::IntoElement {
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

/// The host's name; a remote Docker host says so.
pub fn host_label(host: &HostView, cx: &App) -> String {
    if host.remote {
        let args = [("name", host.name.as_str().into())];
        t(cx, space::HOSTS_LOCATION_REMOTE_LABEL, &args)
    } else {
        host.name.clone()
    }
}
