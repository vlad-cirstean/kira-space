//! What one window needs before its shell shows: its mode, its role, and the stores of its own
//! (mode, layout, tabs, workspace). Role comes before tabs: a wrong role would load another
//! window's tabs and save over them.

use kira_query::error::error_text;
use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, Task};
use kira_query::client;
use kira_wire::bridge::WINDOWS_SERVICE_ENSURE;
use kira_wire::windowsvc::EnsureArgs;

use crate::boot::BootStatus;
use crate::layout::LayoutStore;
use crate::log;
use crate::mode::ModeStore;
use crate::tabs::TabKind;
use crate::tabs::access::TabStores;
use crate::tabs::store::TabsStore;
use crate::tabs::window_move::TabWindowMove;
use crate::windows::WindowIdentity;
use crate::workspace::{RepoRelease, WorkspaceStore};

/// A window's own stores. The app-wide ones are [`crate::stores::Shared`].
#[derive(Clone)]
pub struct WindowStores {
    pub mode: Entity<ModeStore>,
    pub layout: Entity<LayoutStore>,
    pub tabs: Entity<TabsStore>,
    pub workspace: Entity<WorkspaceStore>,
}

pub struct WindowBoot {
    key: String,
    kinds: Vec<Rc<dyn TabKind>>,
    release: Rc<dyn RepoRelease>,
    status: BootStatus,
    identity: Option<WindowIdentity>,
    stores: Option<WindowStores>,
    run: Option<Task<()>>,
}

impl WindowBoot {
    /// Starts the steps at once.
    pub fn new(
        key: String,
        kinds: Vec<Rc<dyn TabKind>>,
        release: Rc<dyn RepoRelease>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut boot = Self {
            key,
            kinds,
            release,
            status: BootStatus::Running,
            identity: None,
            stores: None,
            run: None,
        };
        boot.start(cx);
        boot
    }

    pub fn status(&self) -> &BootStatus {
        &self.status
    }

    /// The window's role, once the backend answered.
    pub fn identity(&self) -> Option<&WindowIdentity> {
        self.identity.as_ref()
    }

    pub fn stores(&self) -> Option<&WindowStores> {
        self.stores.as_ref()
    }

    /// Runs the steps again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if !self.status.restart(cx) {
            return;
        }
        self.start(cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let key = self.key.clone();
        self.run = Some(cx.spawn(async move |this, cx| {
            let outcome: Result<(), (&'static str, String)> = async {
                let ensure = cx.update(|cx| {
                    client::call(
                        WINDOWS_SERVICE_ENSURE,
                        (EnsureArgs {
                            window_key: key.clone(),
                        },),
                        cx,
                    )
                });
                let mode = ensure
                    .await
                    .map_err(|e| ("windows ensure", error_text(&e)))?
                    .mode;
                let identity = WindowIdentity::resolve(key.clone(), cx)
                    .await
                    .map_err(|e| ("window role", error_text(&e)))?;
                let tabs = this
                    .update(cx, |boot, cx| {
                        boot.identity = Some(identity.clone());
                        cx.notify();
                        let stores = boot.stores_for(&identity, cx);
                        stores.mode.update(cx, |m, cx| m.hydrate(&mode, cx));
                        stores.tabs.update(cx, |t, cx| t.hydrate(cx))
                    })
                    .map_err(|e| ("window tabs", e.to_string()))?;
                tabs.await.map_err(|e| ("window tabs", error_text(&e)))?;
                this.update(cx, |boot, cx| {
                    if let Some(stores) = &boot.stores {
                        stores.workspace.update(cx, |w, cx| w.settle_restored(cx));
                        // What another window handed over before this one could listen.
                        if let Some(mover) = stores.tabs.read(cx).mover().cloned() {
                            mover.update(cx, |m, cx| m.pull(cx));
                        }
                    }
                })
                .map_err(|e| ("window tabs", e.to_string()))
            }
            .await;
            this.update(cx, |boot, cx| {
                boot.status = match outcome {
                    Ok(()) => BootStatus::Ready,
                    Err((step, error)) => {
                        log::error("window boot", step, Some(&error));
                        BootStatus::Failed { step, error }
                    }
                };
                cx.notify();
            })
            .ok();
        }));
    }

    /// The stores, built on the first run and kept for a retry.
    fn stores_for(&mut self, identity: &WindowIdentity, cx: &mut Context<Self>) -> WindowStores {
        if let Some(stores) = &self.stores {
            return stores.clone();
        }
        let mode = cx.new(|cx| ModeStore::new(&identity.key, cx));
        let layout = cx.new(LayoutStore::new);
        let tabs = cx.new(|cx| TabsStore::new(identity.clone(), self.kinds.clone(), cx));
        TabStores::register(&identity.key, tabs.clone(), cx);
        let workspace = cx.new(|cx| {
            WorkspaceStore::new(
                identity.clone(),
                tabs.clone(),
                mode.clone(),
                self.release.clone(),
                cx,
            )
        });
        let mover = cx.new(|cx| TabWindowMove::new(identity.clone(), &tabs, mode.clone(), cx));
        tabs.update(cx, |t, _| t.set_mover(mover));
        let stores = WindowStores {
            mode,
            layout,
            tabs,
            workspace,
        };
        self.stores = Some(stores.clone());
        stores
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::{App, TestAppContext};
    use kira_backend::fake::Fake;
    use kira_backend::message::WireError;
    use kira_wire::bridge::{self, TabsListArgs};
    use kira_wire::model::TabRecord;
    use kira_wire::windowsvc::EnsureResult;

    use super::*;
    use crate::behaviour::view_state::KeptState;
    use crate::clock::Clock;
    use crate::persisted::{MemoryStorage, Persisted};
    use crate::windows::{FlushBarriers, WindowRole};

    struct Nothing;

    impl RepoRelease for Nothing {
        fn release(&self, _: &str, _: &mut App) {}
    }

    #[gpui::test]
    fn the_role_is_known_before_tabs_load_and_a_retry_keeps_the_stores(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let down = Arc::new(AtomicBool::new(true));
        fake.on(bridge::WINDOWS_SERVICE_ENSURE, |_: (EnsureArgs,)| {
            Ok(EnsureResult {
                mode: "ade".to_owned(),
            })
        });
        let tabs_down = down.clone();
        fake.on(bridge::TABS_SERVICE_LIST, move |_: (TabsListArgs,)| {
            if tabs_down.load(Ordering::SeqCst) {
                return Err(WireError {
                    code: "E_DOWN".into(),
                    message: "busy".into(),
                    details: None,
                });
            }
            Ok(Vec::<TabRecord>::new())
        });
        cx.update(|cx| {
            crate::testing::install_backend(&fake, cx);
            Clock::install_system(cx);
            FlushBarriers::install(cx);
            TabStores::install(cx);
            cx.set_global(KeptState::default());
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
        });
        let boot = cx.new(|cx| WindowBoot::new("proof-1".into(), Vec::new(), Rc::new(Nothing), cx));
        cx.run_until_parked();
        boot.read_with(cx, |b, _| {
            assert!(matches!(
                b.status(),
                BootStatus::Failed {
                    step: "window tabs",
                    ..
                }
            ));
            assert_eq!(b.identity().map(|i| i.role), Some(WindowRole::Proof));
        });
        let order: Vec<_> = fake
            .calls()
            .into_iter()
            .map(|c| c.method)
            .filter(|m| m == "WindowsService.Ensure" || m == "TabsService.List")
            .collect();
        assert_eq!(order, ["WindowsService.Ensure", "TabsService.List"]);
        let first = boot
            .read_with(cx, |b, _| b.stores().cloned())
            .expect("built");
        let mode = first.mode.read_with(cx, |m, _| m.active().to_owned());
        assert_eq!(mode, "ade", "mode is set before the tabs fail");

        down.store(false, Ordering::SeqCst);
        boot.update(cx, |b, cx| b.retry(cx));
        cx.run_until_parked();
        boot.read_with(cx, |b, _| {
            assert_eq!(b.status(), &BootStatus::Ready);
            let again = b.stores().expect("kept");
            assert_eq!(again.tabs.entity_id(), first.tabs.entity_id());
        });
    }
}
