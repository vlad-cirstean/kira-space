//! App-wide state: the stores every window reads, started in the web's boot order.

use kira_query::error::error_text;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, FutureExt as _, Task};
use kira_core::agents::AgentSessions;
use kira_core::boot::{BootPhase, BootStep};
use kira_core::log;
use kira_core::mobile::MobileAccess;
use kira_core::oplog::OpLog;
use kira_core::repos::CodeRepos;
use kira_core::scripts::CustomScripts;
use kira_core::settings::SettingsStore;
use kira_core::slices::{Slice, SliceWindow};
use kira_core::stores::Shared;
use kira_core::terminals::mobile::MobileTerminals;
use kira_core::text::t;
use kira_core::view::palette::PaletteCommand;
use kira_core::work::app_metrics::AppMetrics;
use kira_core::work::git_credential::GitCredentials;
use kira_core::work::keep_awake::KeepAwake;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_wire::bridge::{self, WorkHostArgs};

/// How long the first settings answer may take before boot fails.
const SETTINGS_WAIT: Duration = Duration::from_secs(15);

/// Asks the backend to stop the agents of every host; it asks the user first.
pub(crate) fn stop_all(cx: &mut App) {
    let args = WorkHostArgs::default();
    let call = client::call(bridge::WORK_SERVICE_ASK_STOP_ALL, (args,), cx);
    log::fire(call, "work", "cannot ask to stop all", cx);
}

pub(crate) struct AppState;

impl Slice for AppState {
    fn name(&self) -> &'static str {
        "app-state"
    }

    /// Stop all has no other entry point in a window's own views.
    fn palette_commands(&self, _win: &SliceWindow, cx: &mut App) -> Vec<PaletteCommand> {
        vec![PaletteCommand {
            id: "work.stopAll".into(),
            label: t(cx, common::ACTION_STOP_ALL_LABEL, &[]).into(),
            run: Rc::new(stop_all),
            moves_focus: false,
        }]
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        vec![
            before_mount("settings", |cx| {
                SettingsStore::install(cx);
                let ready = SettingsStore::ready(cx);
                let executor = cx.background_executor().clone();
                cx.spawn(
                    async move |_| match ready.with_timeout(SETTINGS_WAIT, &executor).await {
                        Ok(Ok(())) => Ok(()),
                        Ok(Err(error)) => anyhow::bail!("settings: {}", error_text(&error)),
                        Err(_) => anyhow::bail!("the backend sent no settings"),
                    },
                )
            }),
            follow("custom scripts", CustomScripts::follow),
            follow("mobile access", MobileAccess::follow),
            follow("mobile terminals", MobileTerminals::follow),
            // Before mount: each window's workspaces follow this list from their first moment.
            BootStep {
                phase: BootPhase::BeforeMount,
                ..follow("code repos", CodeRepos::follow)
            },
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
            Shared::install(store, cx);
            Task::ready(Ok(()))
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui::TestAppContext;
    use kira_backend::Backend;
    use kira_backend::fake::Fake;
    use kira_backend::message::WireError;
    use kira_core::clock::Clock;
    use kira_query::{client, hub};
    use kira_wire::bridge;
    use kira_wire::model::Settings;

    use super::*;

    #[gpui::test]
    fn a_refused_settings_call_fails_the_step_at_once_with_its_text(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.on(bridge::SETTINGS_SERVICE_GET_ALL, |_: [(); 0]| {
            Err::<Settings, _>(WireError {
                code: "E_DENIED".into(),
                message: "no access".into(),
                details: None,
            })
        });
        let backend: Arc<dyn Backend> = fake.clone();
        let step = AppState.boot_steps().remove(0);
        let task = cx.update(|cx| {
            client::install(backend, cx);
            hub::install(fake.events(), cx);
            Clock::install_system(cx);
            (step.run)(cx)
        });
        let outcome = Rc::new(RefCell::new(None));
        let seen = outcome.clone();
        cx.update(|cx| {
            cx.spawn(async move |_| *seen.borrow_mut() = Some(task.await))
                .detach();
        });
        cx.run_until_parked();
        let error = outcome
            .borrow_mut()
            .take()
            .expect("the step ended")
            .unwrap_err();
        assert!(error.to_string().contains("settings: no access"), "{error}");
    }
}
