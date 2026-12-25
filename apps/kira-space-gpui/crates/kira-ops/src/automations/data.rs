//! What the Automations views read from the backend: the run files' state and the runs, both kept
//! live by their pushes, once for the whole app.

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use kira_core::runs::RunList;
use kira_core::scripts::CustomScripts;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::scriptruns::Run;
use kira_wire::scripts::{CustomScript, FileProblem, Smart, Snapshot};

pub(crate) const BUILTIN_TOOLS: [&str; 7] = [
    "Read",
    "Grep",
    "Glob",
    "Edit",
    "Write",
    "NotebookEdit",
    "Bash",
];

pub(crate) struct Automations {
    files: Hydrated<Snapshot>,
    /// The app's run list, sorted newest first.
    runs: Vec<Run>,
    listed: bool,
    default_model: String,
    agent_label: String,
    models: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

/// Draws `V` again when the script list moves.
pub(crate) fn observe_scripts<V: 'static>(cx: &mut Context<V>) -> Option<Subscription> {
    Shared::<CustomScripts>::try_get(cx).map(|scripts| cx.observe(&scripts, |_, _, cx| cx.notify()))
}

impl Automations {
    fn new(cx: &mut Context<Self>) -> Self {
        let files = hydrate(
            w::CUSTOM_SCRIPTS_CHANGED,
            b::CUSTOM_SCRIPTS_SERVICE_LIST,
            [],
            cx,
        );
        let list = RunList::shared(cx);
        let mut subscriptions = vec![
            files.observe(cx),
            cx.observe(&list, |this, list, cx| this.take_runs(&list, cx)),
        ];
        subscriptions.extend(observe_scripts(cx));
        let agent = client::call(b::AGENT_SERVICE_INFO, [], cx);
        cx.spawn(async move |this, cx| {
            let info = agent.wait().await;
            this.update(cx, |this, cx| {
                if let Ok(info) = info {
                    this.default_model = info.default_model;
                    this.agent_label = info.label;
                    this.models = info.models.into_iter().map(|m| m.id).collect();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        let mut this = Self {
            files,
            runs: Vec::new(),
            listed: false,
            default_model: String::new(),
            agent_label: String::new(),
            models: Vec::new(),
            _subscriptions: subscriptions,
        };
        this.take_runs(&list, cx);
        this
    }

    fn take_runs(&mut self, list: &Entity<RunList>, cx: &mut Context<Self>) {
        let list = list.read(cx);
        self.listed = list.listed(cx);
        self.runs = list.newest_first(cx);
        cx.notify();
    }

    /// Whether the run list has answered.
    pub(crate) fn listed(&self) -> bool {
        self.listed
    }

    pub(crate) fn of(cx: &mut App) -> Entity<Self> {
        if let Some(store) = Shared::<Self>::try_get(cx) {
            return store;
        }
        let store = cx.new(Self::new);
        Shared::install(store.clone(), cx);
        store
    }

    pub(crate) fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// The store, once something of the slice made it.
    pub(crate) fn of_existing(cx: &App) -> Option<Entity<Self>> {
        Shared::<Self>::try_get(cx)
    }

    pub(crate) fn scripts<'a>(&self, cx: &'a App) -> &'a [CustomScript] {
        Shared::<CustomScripts>::try_get(cx).map_or(&[], |s| s.read(cx).scripts())
    }

    pub(crate) fn script<'a>(&self, id: &str, cx: &'a App) -> Option<&'a CustomScript> {
        self.scripts(cx).iter().find(|s| s.id == id)
    }

    fn snapshot<'a>(&'a self, cx: &'a App) -> Option<&'a Snapshot> {
        self.files.state(cx).value.as_ref()
    }

    pub(crate) fn problems<'a>(&'a self, cx: &'a App) -> &'a [FileProblem] {
        self.snapshot(cx).map_or(&[], |s| s.problems.as_slice())
    }

    /// The active provider's name, as messages take it for `{agent}`.
    pub(crate) fn agent_label(&self, cx: &App) -> String {
        if self.agent_label.is_empty() {
            t(cx, common::ORIGIN_AGENT_LABEL, &[])
        } else {
            self.agent_label.clone()
        }
    }

    pub(crate) fn models(&self) -> &[String] {
        &self.models
    }

    pub(crate) fn default_model(&self) -> &str {
        &self.default_model
    }

    pub(crate) fn secret_storage(&self, cx: &App) -> bool {
        self.snapshot(cx)
            .is_some_and(|s| s.secret_storage.available)
    }

    /// A new smart script's settings, on the active provider's default model.
    pub(crate) fn default_smart(&self) -> Smart {
        Smart {
            model: self.default_model.clone(),
            max_budget_usd: 1.0,
            no_cost_cap: false,
            timeout: "15m".into(),
            tools: BUILTIN_TOOLS.map(String::from).to_vec(),
            bash_patterns: Vec::new(),
            mcp: Vec::new(),
        }
    }
}
