//! App-wide state: the stores every window reads, started in the web's boot order.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use kira_core::agents::AgentSessions;
use kira_core::boot::{BootPhase, BootStep};
use kira_core::mobile::MobileAccess;
use kira_core::oplog::OpLog;
use kira_core::scripts::CustomScripts;
use kira_core::settings::SettingsStore;
use kira_core::slices::Slice;
use kira_core::tabs::access::TabStores;
use kira_core::terminals::mobile::MobileTerminals;
use kira_core::windows::{FlushWiring, Windows};
use kira_core::work::app_metrics::AppMetrics;
use kira_core::work::git_credential::GitCredentials;
use kira_core::work::keep_awake::KeepAwake;

/// How long the first settings answer may take before boot fails.
const SETTINGS_WAIT: Duration = Duration::from_secs(15);
const SETTINGS_POLL: Duration = Duration::from_millis(20);

/// An app-wide store, kept alive for the app's life.
pub(crate) struct Held<T: 'static> {
    _store: Entity<T>,
}

impl<T: 'static> Global for Held<T> {}

pub(crate) struct AppState;

impl Slice for AppState {
    fn name(&self) -> &'static str {
        "app-state"
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        vec![
            before_mount("window registries", |cx| {
                Windows::install(cx);
                FlushWiring::install(cx);
                TabStores::install(cx);
                Task::ready(Ok(()))
            }),
            before_mount("settings", |cx| {
                SettingsStore::install(cx);
                cx.spawn(async move |cx| {
                    let mut waited = Duration::ZERO;
                    while !cx.update(|cx| SettingsStore::loaded(cx)) {
                        if waited >= SETTINGS_WAIT {
                            anyhow::bail!("the backend sent no settings");
                        }
                        cx.background_executor().timer(SETTINGS_POLL).await;
                        waited += SETTINGS_POLL;
                    }
                    Ok(())
                })
            }),
            follow("custom scripts", CustomScripts::follow),
            follow("mobile access", MobileAccess::follow),
            follow("mobile terminals", MobileTerminals::follow),
            follow("keep awake", KeepAwake::follow),
            follow("git credentials", GitCredentials::follow),
            follow("agent sessions", AgentSessions::follow),
            follow("op log", OpLog::follow),
            follow("app metrics", AppMetrics::follow),
        ]
    }
}

fn before_mount(
    name: &'static str,
    run: impl Fn(&mut App) -> Task<anyhow::Result<()>> + 'static,
) -> BootStep {
    BootStep {
        name,
        phase: BootPhase::BeforeMount,
        run: Rc::new(run),
    }
}

/// An optional step: builds the store, follows the backend, keeps it.
fn follow<T: Default + 'static>(
    name: &'static str,
    follow: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> BootStep {
    BootStep {
        name,
        phase: BootPhase::Optional,
        run: Rc::new(move |cx| {
            let store = cx.new(|cx| {
                let mut store = T::default();
                follow(&mut store, cx);
                store
            });
            cx.set_global(Held { _store: store });
            Task::ready(Ok(()))
        }),
    }
}
