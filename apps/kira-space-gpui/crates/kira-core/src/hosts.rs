//! The remote hosts: one pushed list for every badge, row and indicator, and how a state reads.

use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::space;
use kira_query::error::error_text;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::controls::{Tone, status_dot};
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
        if let Some(held) = Shared::<Self>::try_get(cx) {
            return held;
        }
        let list = cx.new(Self::new);
        Shared::install(list.clone(), cx);
        list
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

/// The host's name; a remote Docker host says so.
pub fn host_label(host: &HostView, cx: &App) -> String {
    if host.remote {
        let args = [("name", host.name.as_str().into())];
        t(cx, space::HOSTS_LOCATION_REMOTE_LABEL, &args)
    } else {
        host.name.clone()
    }
}
