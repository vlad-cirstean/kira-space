//! What the Automations views read from the backend: the run files' state and the runs, both kept
//! live by their pushes, once for the whole app.

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use kira_core::runs::upsert_run;
use kira_core::scripts::CustomScripts;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_query::hub;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::scriptruns::{ListArgs, Run};
use kira_wire::scripts::{CustomScript, FileProblem, Smart, Snapshot};

const LIST_LIMIT: i64 = 200;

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
    runs: Vec<Run>,
    default_model: String,
    agent_label: String,
    _subscriptions: Vec<Subscription>,
}

impl Automations {
    fn new(cx: &mut Context<Self>) -> Self {
        let files = hydrate(
            w::CUSTOM_SCRIPTS_CHANGED,
            b::CUSTOM_SCRIPTS_SERVICE_LIST,
            [],
            cx,
        );
        let weak = cx.weak_entity();
        let changed = hub::subscribe(w::SCRIPT_RUNS_CHANGED, cx, move |push, cx| {
            let Ok(run) = push.payload else { return };
            weak.update(cx, |this, cx| {
                upsert_run(&mut this.runs, run);
                cx.notify();
            })
            .ok();
        });
        let mut subscriptions = vec![files.observe(cx), changed];
        if let Some(scripts) = Shared::<CustomScripts>::try_get(cx) {
            subscriptions.push(cx.observe(&scripts, |_, _, cx| cx.notify()));
        }
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_LIST,
            (ListArgs {
                limit: LIST_LIMIT,
                ..ListArgs::default()
            },),
            cx,
        );
        let agent = client::call(b::AGENT_SERVICE_INFO, [], cx);
        cx.spawn(async move |this, cx| {
            let (listed, info) = (call.wait().await, agent.wait().await);
            this.update(cx, |this, cx| {
                // A push that beat the answer is newer than its row.
                if let Ok(listed) = listed {
                    let pushed = std::mem::replace(&mut this.runs, listed);
                    for run in pushed {
                        upsert_run(&mut this.runs, run);
                    }
                }
                if let Ok(info) = info {
                    this.default_model = info.default_model;
                    this.agent_label = info.label;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            files,
            runs: Vec::new(),
            default_model: String::new(),
            agent_label: String::new(),
            _subscriptions: subscriptions,
        }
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
