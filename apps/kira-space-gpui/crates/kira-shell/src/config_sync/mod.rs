//! The shared configuration: its pushed status, the names of its modules and units, the toast of a
//! new commit and the review window.

mod review;
mod toast;

use gpui::{App, Context, Entity, Subscription};
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git, space};
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{CONFIG_SYNC_SERVICE_OPEN_REVIEW, CONFIG_SYNC_SERVICE_STATUS};
use kira_wire::channels::CONFIG_SYNC_CHANGED;
use kira_wire::configsync::Status;

pub(crate) use review::ReviewWindow;
pub(crate) use toast::ToastHost;

/// The status every change pushes, so nothing polls.
pub(crate) struct ConfigSync {
    status: Hydrated<Status>,
    _changes: Subscription,
}

impl ConfigSync {
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        Shared::get_or_new(cx, Self::new)
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let status = hydrate(CONFIG_SYNC_CHANGED, CONFIG_SYNC_SERVICE_STATUS, [], cx);
        let _changes = status.observe(cx);
        Self { status, _changes }
    }

    pub(crate) fn status<'a>(&'a self, cx: &'a App) -> Option<&'a Status> {
        self.status.state(cx).value.as_ref()
    }

    pub(crate) fn error<'a>(&'a self, cx: &'a App) -> Option<&'a kira_query::client::CallError> {
        self.status.state(cx).error.as_ref()
    }

    /// Takes the status a change answered with.
    pub(crate) fn set(&mut self, status: Status, cx: &mut Context<Self>) {
        self.status.set(status, cx);
    }
}

pub(crate) fn open_review(cx: &App) {
    let call = client::call(CONFIG_SYNC_SERVICE_OPEN_REVIEW, [], cx);
    kira_core::log::fire(call, "configSync", "cannot open the review window", cx);
}

pub(crate) fn module_label(module: &str, cx: &App) -> String {
    let message: Message = match module {
        "connections" => common::MODULE_CONNECTIONS_LABEL,
        "api" => space::SETTINGS_CONFIG_SYNC_MODULE_API_LABEL,
        "runs" => space::SETTINGS_CONFIG_SYNC_MODULE_RUNS_LABEL,
        "workflows" => space::SETTINGS_CONFIG_SYNC_MODULE_WORKFLOWS_LABEL,
        "steps" => space::SETTINGS_CONFIG_SYNC_MODULE_STEPS_LABEL,
        "agent" => space::SETTINGS_CONFIG_SYNC_MODULE_AGENT_LABEL,
        "prompts" => space::SETTINGS_CONFIG_SYNC_MODULE_PROMPTS_LABEL,
        "repos" => git::TOOLBAR_REPO_SETTINGS_TOOLTIP,
        other => return other.to_owned(),
    };
    t(cx, message, &[])
}
