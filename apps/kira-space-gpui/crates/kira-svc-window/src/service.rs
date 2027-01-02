//! `WindowService`: the windows as the app reports them, `LifecycleService` and `WindowsService`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use kira_base::ids::new_id;
use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, QuitAnswer, Registry, Service, ServiceError, Shell, codes};
use kira_svc_notify::Notifier;
use kira_svc_prompts::{Router, Windows};
use kira_svc_settings::SettingsService;
use kira_svc_store::Db;
use kira_svc_tabs::{DropAt, TabWindows, TabsService, windows};
use kira_wire::appstorage::{WindowBounds, WindowRecord};
use kira_wire::bridge::{
    CAPTURE_SERVICE_STATUS, LIFECYCLE_SERVICE_CANCEL_QUIT, LIFECYCLE_SERVICE_CLOSE_DISCARDING,
    LIFECYCLE_SERVICE_CONFIRM_QUIT, LIFECYCLE_SERVICE_FLUSHED, LIFECYCLE_SERVICE_QUIT_STATUS,
    LIFECYCLE_SERVICE_SET_UNSAVED, LIFECYCLE_SERVICE_WINDOW_FLUSHED, TabDrop,
    WINDOWS_SERVICE_ENSURE, WINDOWS_SERVICE_OPEN_NEW, WINDOWS_SERVICE_SET_MODE,
};
use kira_wire::channels::{CAPTURE_STATUS, WINDOWS_CHANGED};
use kira_wire::hostcall::{
    CloseAnswer, OsEvent, OsEventKind, ShortcutArgs, WindowEvent, WindowKeyArgs, WindowKind,
    WindowOpenArgs, WindowState,
};
use kira_wire::windowsvc::EnsureResult;
use tokio::time::timeout;

use crate::bounds::Bounds;
use crate::closing::Closing;
use crate::first::{self, First};
use crate::hotkey::{self, Hotkey, Shortcuts};
use crate::lane::Lane;
use crate::place;
use crate::quit::Quit;
use crate::registry::{Listed, Registry as Windowlist};
use crate::work::{LiveWork, SystemWoke, WindowClosed};

/// The modules a window can be in, the default first.
const MODES: [&str; 6] = ["git", "automations", "ade", "studio", "api", "docker"];
/// The longest one window call may take.
const HOST_LIMIT: Duration = Duration::from_secs(10);
const MAX_UNSAVED: i64 = 100_000;

pub struct Deps {
    pub db: Db,
    pub tabs: Arc<TabsService>,
    pub settings: Arc<SettingsService>,
    /// A Wayland session: the chord is only asked for, and window positions are unknown.
    pub wayland: bool,
    /// The app's windows survived the backend: keep their rows.
    pub restarted: bool,
    pub closed: Vec<Arc<dyn WindowClosed>>,
    pub woke: Vec<Arc<dyn SystemWoke>>,
    pub work: Vec<Arc<dyn LiveWork>>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) registry: Windowlist,
    pub(crate) closing: Closing,
    pub(crate) bounds: HashMap<String, Bounds>,
    pub(crate) quit: Quit,
}

pub struct WindowService {
    pub(crate) me: Weak<WindowService>,
    pub(crate) db: Db,
    tabs: Arc<TabsService>,
    settings: Arc<SettingsService>,
    wayland: bool,
    hotkey: Hotkey,
    restarted: bool,
    closed: Vec<Arc<dyn WindowClosed>>,
    woke: Vec<Arc<dyn SystemWoke>>,
    pub(crate) work: Vec<Arc<dyn LiveWork>>,
    pub(crate) state: Mutex<State>,
    pub(crate) lane: Lane,
    ctx: OnceLock<Ctx>,
    router: OnceLock<Arc<Router>>,
    notifier: OnceLock<Arc<Notifier>>,
}

impl WindowService {
    pub fn new(deps: Deps) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            db: deps.db,
            tabs: deps.tabs,
            settings: deps.settings,
            wayland: deps.wayland,
            hotkey: Hotkey::default(),
            restarted: deps.restarted,
            closed: deps.closed,
            woke: deps.woke,
            work: deps.work,
            state: Mutex::default(),
            lane: Lane::new(),
            ctx: OnceLock::new(),
            router: OnceLock::new(),
            notifier: OnceLock::new(),
        })
    }

    /// The router that shows this service's windows its popups, made from this service.
    pub fn set_router(&self, router: Arc<Router>) {
        // A second one is never made.
        self.router.set(router).ok();
    }

    /// Who answers a click on a desktop note, made from this service.
    pub fn set_notifier(&self, notifier: Arc<Notifier>) {
        self.notifier.set(notifier).ok();
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    pub(crate) fn ctx(&self) -> Option<&Ctx> {
        self.ctx.get()
    }

    pub(crate) fn router(&self) -> Option<&Arc<Router>> {
        self.router.get()
    }

    /// After a window came or went. Never call it under the state lock.
    fn changed(&self) {
        if let Some(ctx) = self.ctx() {
            ctx.events().emit(WINDOWS_CHANGED, ());
        }
        if let Some(router) = self.router() {
            router.reroute();
        }
    }

    /// Puts `record`'s window in the list, before the app is asked to show it.
    fn register_window(&self, kind: &WindowKind, record: &WindowRecord, ephemeral: bool) {
        let bounds = record.bounds.clone();
        let ephemeral = ephemeral || *kind == WindowKind::POPUP;
        let writer = self
            .ctx()
            .filter(|_| *kind != WindowKind::POPUP)
            .map(|ctx| Bounds::new(ctx, self.db.clone(), record.key.clone()));
        let mut state = self.state();
        state.registry.add(
            &record.key,
            Listed {
                order: record.order,
                ephemeral,
                bounds: bounds.unwrap_or_default(),
                ..Listed::default()
            },
        );
        match writer {
            Some(writer) => state.bounds.insert(record.key.clone(), writer),
            None => state.bounds.remove(&record.key),
        };
    }

    /// Asks the app for `record`'s window, which is already in the list. A slow answer keeps the
    /// window, since one nobody owns would be left; a refusal drops it.
    async fn ask_open(&self, ctx: &Ctx, kind: WindowKind, record: WindowRecord) {
        let key = record.key.clone();
        let args = WindowOpenArgs { kind, record };
        let host = ctx.host();
        let open = host.call("window.open", move |host| host.window_open(args));
        match timeout(HOST_LIMIT, open).await {
            Ok(Ok(_)) => {}
            Err(_) => tracing::warn!(scope = "window", key, "app slow to open a window"),
            Ok(Err(error)) => {
                tracing::error!(scope = "window", key, error = %error.message, "open window failed");
                {
                    let mut state = self.state();
                    state.registry.remove(&key);
                    state.bounds.remove(&key);
                }
                self.changed();
            }
        }
    }

    async fn open(&self, ctx: &Ctx, kind: WindowKind, record: WindowRecord) {
        let ephemeral = first::ephemeral_key(&record.key);
        self.register_window(&kind, &record, ephemeral);
        self.changed();
        self.ask_open(ctx, kind, record).await;
    }

    /// Shows a window one service owns under its own key, such as a review window. Nothing is
    /// done before the start.
    pub fn open_keyed(&self, key: String) -> BoxFuture<'static, ()> {
        let (ctx, service) = (self.ctx().cloned(), self.me.upgrade());
        Box::pin(async move {
            let (Some(ctx), Some(service)) = (ctx, service) else {
                return;
            };
            let record = WindowRecord {
                key,
                order: 0,
                bounds: None,
            };
            service.open(&ctx, WindowKind::KEYED, record).await;
        })
    }

    /// Calls `window.close` or `window.raise` for `key`, logging a failure.
    pub(crate) async fn window_call(&self, ctx: &Ctx, method: &'static str, key: &str) {
        let args = WindowKeyArgs {
            key: key.to_owned(),
        };
        let host = ctx.host();
        let call = host.call(method, move |host| match method {
            "window.close" => host.window_close(args),
            _ => host.window_raise(args),
        });
        match timeout(HOST_LIMIT, call).await {
            Ok(Ok(result)) if result.found => {}
            Ok(Ok(_)) => tracing::warn!(scope = "window", method, key, "app has no such window"),
            Ok(Err(error)) => {
                tracing::warn!(scope = "window", method, key, error = %error.message, "window call failed");
            }
            Err(_) => tracing::warn!(scope = "window", method, key, "window call timed out"),
        }
    }

    /// Makes the registered chord the one the settings name.
    async fn apply_hotkey(&self, ctx: &Ctx) {
        let capture = self.settings.current().capture.clone();
        let shortcuts = HostShortcuts(ctx);
        let changed = self
            .hotkey
            .apply(&shortcuts, self.wayland, capture.enabled, capture.hotkey)
            .await;
        if let Some(state) = changed {
            ctx.events().emit(CAPTURE_STATUS, state);
        }
    }

    /// Opens a further window, as the title bar and the menu do.
    async fn open_new(&self, ctx: &Ctx) -> Result<(), ServiceError> {
        let record = self
            .db
            .write(ctx, |tx| windows::append(tx, &new_id(), None))
            .await?;
        self.open(ctx, WindowKind::NORMAL, record).await;
        Ok(())
    }

    async fn reopen_one(&self, ctx: &Ctx) -> Option<String> {
        if let Some(key) = self.state().registry.main_key() {
            return Some(key.to_owned());
        }
        if !self.state().registry.is_empty() {
            return None;
        }
        match self.db.write(ctx, first::reopened).await {
            Ok(record) => {
                let key = record.key.clone();
                self.open(ctx, WindowKind::NORMAL, record).await;
                Some(key)
            }
            Err(error) => {
                tracing::error!(scope = "window", error = %error.message, "reopen failed");
                None
            }
        }
    }

    /// The window of `key` closed for good.
    fn window_closed(&self, key: &str) {
        let (bounds, delete) = {
            let mut state = self.state();
            state.quit.ack(key);
            let Some(entry) = state.registry.remove(key) else {
                return;
            };
            state.closing.forget(key);
            let delete =
                crate::registry::close_decision(entry.ephemeral, state.registry.real_count()).1;
            (state.bounds.remove(key), delete)
        };
        for hook in &self.closed {
            hook.window_closed(key);
        }
        self.tabs.forget_window(key);
        if let Some(ctx) = self.ctx() {
            let (ctx, db, tabs) = (ctx.detached(), self.db.clone(), self.tabs.clone());
            let key = key.to_owned();
            self.lane.push(async move {
                if let Some(bounds) = bounds {
                    bounds.finish(&ctx, &db, &key).await;
                }
                if !delete {
                    return;
                }
                if let Err(error) = tabs.delete_window(&ctx, key.clone()).await {
                    tracing::warn!(scope = "window", key, error = %error.message, "delete window row");
                }
            });
        }
        self.changed();
    }

    fn report(&self, state: WindowState) {
        let key = state.key.as_str();
        if state.event == WindowEvent::CLOSED {
            self.window_closed(key);
        } else if state.event == WindowEvent::SHORTCUT {
            tracing::debug!(scope = "window", "shortcut press has no taker yet");
        } else {
            self.update_window(state.event, key, state.bounds);
        }
    }

    fn update_window(&self, event: WindowEvent, key: &str, bounds: Option<WindowBounds>) {
        let mut state = self.state();
        let State {
            registry,
            bounds: writers,
            ..
        } = &mut *state;
        if registry.get(key).is_none() {
            tracing::debug!(scope = "window", key, event = %event.0, "report for an unknown window");
            return;
        }
        if event == WindowEvent::FOCUSED {
            registry.focus(key);
            return;
        }
        let Some(entry) = registry.get_mut(key) else {
            return;
        };
        if event == WindowEvent::OPENED {
            if let Some(bounds) = bounds {
                entry.bounds = bounds;
            }
        } else if event == WindowEvent::BOUNDS {
            if let Some(bounds) = bounds {
                entry.bounds = bounds.clone();
                if let Some(writer) = writers.get(key) {
                    writer.moved(bounds);
                }
            }
        } else if event == WindowEvent::BLURRED {
            entry.focused = false;
        } else if event == WindowEvent::HIDDEN {
            entry.hidden = true;
            entry.focused = false;
        } else if event == WindowEvent::SHOWN {
            entry.hidden = false;
        } else {
            tracing::warn!(scope = "window", event = %event.0, "unknown window report");
        }
    }

    async fn start_windows(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        // Set once; a second start keeps the first.
        self.ctx.set(ctx.clone()).ok();
        self.lane.run(&ctx);
        let service = self.me.clone();
        self.settings.on_applied(Arc::new(move |ctx, _| {
            let service = service.upgrade();
            Box::pin(async move {
                if let Some(service) = service {
                    service.apply_hotkey(&ctx).await;
                }
            })
        }));
        let windows: Weak<dyn TabWindows> = self.me.clone();
        self.tabs.set_windows(windows);
        let restarted = self.restarted;
        let stored: Vec<First> = self
            .db
            .write(&ctx, move |tx| first::rows(tx, restarted))
            .await?;
        // Listed before any report is heard: a close must find its window.
        for First { record, ephemeral } in &stored {
            self.register_window(&WindowKind::NORMAL, record, *ephemeral);
        }
        self.changed();
        let service = self.clone();
        let opening = ctx.clone();
        ctx.spawn("first windows", async move {
            service.apply_hotkey(&opening).await;
            for First { record, .. } in stored {
                service.ask_open(&opening, WindowKind::NORMAL, record).await;
            }
            Ok(())
        });
        Ok(())
    }

    fn reopen_requested(&self) {
        let (Some(ctx), Some(service)) = (self.ctx(), self.me.upgrade()) else {
            return;
        };
        if !self.state().registry.is_empty() {
            return;
        }
        let work = ctx.clone();
        ctx.spawn("reopen", async move {
            service.reopen_one(&work).await;
            Ok(())
        });
    }

    fn note_clicked(&self, id: String) {
        let (Some(ctx), Some(notifier)) = (self.ctx(), self.notifier.get().cloned()) else {
            return;
        };
        ctx.spawn("note click", async move {
            notifier.clicked(&id).await;
            Ok(())
        });
    }

    async fn ensure(&self, ctx: &Ctx, key: String) -> Result<EnsureResult, ServiceError> {
        if key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        self.db
            .write(ctx, move |tx| {
                windows::ensure(tx, &key)?;
                Ok(EnsureResult {
                    mode: windows::mode(tx, &key, &MODES)?,
                })
            })
            .await
    }

    async fn set_mode(&self, ctx: &Ctx, key: String, mode: String) -> Result<(), ServiceError> {
        if key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        self.db
            .write(ctx, move |tx| windows::set_mode(tx, &key, &mode, &MODES))
            .await
    }

    fn set_unsaved(&self, key: String, count: i64) -> Result<(), ServiceError> {
        if key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        if !(0..=MAX_UNSAVED).contains(&count) {
            return Err(ServiceError::new(
                codes::CONTRACT,
                format!("count must be 0 to {MAX_UNSAVED}"),
            ));
        }
        self.state().closing.set_unsaved(key, count);
        Ok(())
    }

    async fn close_discarding(&self, ctx: &Ctx, key: String) -> Result<(), ServiceError> {
        if key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        let open = {
            let mut state = self.state();
            state.closing.release(&key);
            state.registry.get(&key).is_some()
        };
        if open {
            self.window_call(ctx, "window.close", &key).await;
        }
        Ok(())
    }
}

struct HostShortcuts<'a>(&'a Ctx);

impl Shortcuts for HostShortcuts<'_> {
    fn register(&self, accelerator: String) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let args = ShortcutArgs { accelerator };
            let host = self.0.host();
            let call = host.call("shortcut.register", move |h| h.shortcut_register(args));
            match timeout(HOST_LIMIT, call).await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => Err(error.message),
                Err(_) => Err("shortcut.register: no answer".to_owned()),
            }
        })
    }

    fn unregister(&self, accelerator: String) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let args = ShortcutArgs { accelerator };
            let host = self.0.host();
            let call = host.call("shortcut.unregister", move |h| h.shortcut_unregister(args));
            if !matches!(timeout(HOST_LIMIT, call).await, Ok(Ok(_))) {
                tracing::debug!(scope = "capture", "unregister global shortcut");
            }
        })
    }
}

impl TabWindows for WindowService {
    fn real(&self) -> Vec<String> {
        self.state().registry.real()
    }

    fn drag_out(&self) -> bool {
        hotkey::positions_known(self.wayland)
    }

    fn drop_at(&self, source: &str, drop: &TabDrop) -> DropAt {
        place::drop_at(source, self.state().registry.iter(), drop)
    }

    fn open(&self, record: WindowRecord) -> BoxFuture<'static, ()> {
        let (ctx, service) = (self.ctx().cloned(), self.me.upgrade());
        Box::pin(async move {
            let (Some(ctx), Some(service)) = (ctx, service) else {
                return;
            };
            // Bounds are set for a torn-off window only.
            let kind = match record.bounds {
                Some(_) => WindowKind::TORN,
                None => WindowKind::NORMAL,
            };
            service.open(&ctx, kind, record).await;
        })
    }

    fn raise(&self, key: String) -> BoxFuture<'static, ()> {
        let (ctx, service) = (self.ctx().cloned(), self.me.upgrade());
        Box::pin(async move {
            if let (Some(ctx), Some(service)) = (ctx, service) {
                service.window_call(&ctx, "window.raise", &key).await;
            }
        })
    }

    fn close(&self, key: String) -> BoxFuture<'static, bool> {
        let (ctx, service) = (self.ctx().cloned(), self.me.upgrade());
        Box::pin(async move {
            let (Some(ctx), Some(service)) = (ctx, service) else {
                return false;
            };
            let open = service.state().registry.get(&key).is_some();
            if open {
                service.window_call(&ctx, "window.close", &key).await;
            }
            open
        })
    }
}

impl Shell for WindowService {
    fn window(&self, state: WindowState) {
        self.report(state);
    }

    fn os(&self, event: OsEvent) {
        if event.event == OsEventKind::REOPEN {
            self.reopen_requested();
        } else if event.event == OsEventKind::WAKE {
            for hook in &self.woke {
                hook.system_woke();
            }
        } else if event.event == OsEventKind::NOTIFICATION_CLICK {
            self.note_clicked(event.id);
        } else {
            tracing::debug!(scope = "window", event = %event.event.0, "os report has no taker yet");
        }
    }

    fn close(&self, key: String) -> BoxFuture<'static, CloseAnswer> {
        self.close_window(key)
    }

    fn quit(&self) -> BoxFuture<'static, QuitAnswer> {
        let service = self.me.upgrade();
        Box::pin(async move {
            match service {
                Some(service) => service.run_quit().await,
                None => QuitAnswer::Proceed,
            }
        })
    }
}

impl Windows for WindowService {
    fn registered(&self, key: &str) -> bool {
        self.state().registry.get(key).is_some()
    }

    fn main(&self) -> Option<String> {
        self.state().registry.main_key().map(str::to_owned)
    }

    fn focused(&self, key: &str) -> bool {
        self.state().registry.get(key).is_some_and(|e| e.focused)
    }

    fn focus(&self, key: &str) {
        let (Some(ctx), Some(service)) = (self.ctx(), self.me.upgrade()) else {
            return;
        };
        let (work, key) = (ctx.clone(), key.to_owned());
        ctx.spawn("window raise", async move {
            tracing::info!(scope = "window", key, "window raise");
            service.window_call(&work, "window.raise", &key).await;
            Ok(())
        });
    }

    fn reopen(&self) -> BoxFuture<'static, Option<String>> {
        let (ctx, service) = (self.ctx().cloned(), self.me.upgrade());
        Box::pin(async move {
            let (ctx, service) = (ctx?, service?);
            service.reopen_one(&ctx).await
        })
    }
}

impl Service for WindowService {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.shell(self.clone());
        to.method(
            CAPTURE_SERVICE_STATUS,
            |service: Arc<Self>, _, _| async move { Ok(service.hotkey.state()) },
        );
        to.method(
            LIFECYCLE_SERVICE_QUIT_STATUS,
            |service: Arc<Self>, _, _| async move { Ok(service.quit_status().await) },
        );
        to.method(
            LIFECYCLE_SERVICE_CONFIRM_QUIT,
            |service: Arc<Self>, ctx, (args,)| async move { service.confirm_quit(&ctx, &args.work) },
        );
        to.method(
            LIFECYCLE_SERVICE_CANCEL_QUIT,
            |service: Arc<Self>, _, _| async move {
                service.cancel_quit();
                Ok(())
            },
        );
        to.method(
            LIFECYCLE_SERVICE_FLUSHED,
            |service: Arc<Self>, _, (args,)| async move {
                service.state().quit.ack(&args.window_key);
                Ok(())
            },
        );
        to.method(
            LIFECYCLE_SERVICE_WINDOW_FLUSHED,
            |service: Arc<Self>, _, (args,)| async move {
                let mut state = service.state();
                state.closing.flushed(&args.window_key);
                state.quit.ack(&args.window_key);
                Ok(())
            },
        );
        to.method(
            LIFECYCLE_SERVICE_SET_UNSAVED,
            |service: Arc<Self>, _, (args,)| async move {
                service.set_unsaved(args.window_key, args.count)
            },
        );
        to.method(
            LIFECYCLE_SERVICE_CLOSE_DISCARDING,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.close_discarding(&ctx, args.window_key).await
            },
        );
        to.method(
            WINDOWS_SERVICE_ENSURE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.ensure(&ctx, args.window_key).await
            },
        );
        to.method(
            WINDOWS_SERVICE_SET_MODE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.set_mode(&ctx, args.window_key, args.mode).await
            },
        );
        to.method(
            WINDOWS_SERVICE_OPEN_NEW,
            |service: Arc<Self>, ctx, _| async move { service.open_new(&ctx).await },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(self.start_windows(ctx))
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.finish_bounds().await;
            self.lane.sync().await;
        })
    }
}
