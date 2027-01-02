//! The windows the backend opens: one shell view per window key, bound to boot and the backend's
//! close decision.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crate::geometry::{self, Screen};
use crate::{new_key, platform, unsaved};
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, Bounds, Context, DisplayId, Entity, Global,
    IntoElement, KeyBinding, ParentElement as _, Pixels, Render, Styled as _, Subscription, Task,
    TitlebarOptions, Window, WindowBounds, WindowId, WindowKind as NativeKind, WindowOptions,
    actions, div, point, px, size,
};
use kira_backend::{Backend, CallError};
use kira_core::actions::Actions;
use kira_core::announce;
use kira_core::boot::{Boot, BootStatus};
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::log;
use kira_core::per_window;
use kira_core::shortcuts::ShortcutId;
use kira_core::slices::{Contributions, SliceWindow, Slices};
use kira_core::tabs::access::TabStores;
use kira_core::tabs::store::TabsStore;
use kira_core::view::PRODUCT;
use kira_core::view::boot_failure::{LaunchNotice, boot_failure, launch_failure, preparing};
use kira_core::view::confirm::{ConfirmHost, ask};
use kira_core::view::frame::WorkbenchFrameView;
use kira_core::view::menu::MenuHost;
use kira_core::view::overlays::{OverlayRegistry, WindowOverlays};
use kira_core::view::palette::PaletteHost;
use kira_core::view::panel_search::FindInPanel;
use kira_core::view::toasts::ToastHost;
use kira_core::view::update::{self, UpdateView};
use kira_core::view::window_boot::WindowBoot;
use kira_core::windows::{WindowRole, Windows as Registry};
use kira_query::hub;
use kira_wire::Channel;
use kira_wire::appstorage::WindowBounds as ReportedBounds;
use kira_wire::channels::{
    MENU_API_ENVIRONMENTS, MENU_CHECK_FOR_UPDATES, MENU_COMMAND_PALETTE, MENU_IMPORT, MENU_NEW,
    MENU_NEW_ALTERNATE, MENU_REVIEW_CODE, MENU_TAB_CLOSE, MENU_TAB_NEXT, MENU_TAB_PREV,
    MENU_TOGGLE_OPERATIONS_PANEL, MENU_TOGGLE_PROJECT_PANEL, MENU_VIEW_FIND,
};
use kira_wire::hostcall::{CloseAction, WindowEvent, WindowKind, WindowOpenArgs, WindowState};

/// What a window does with the backend's answer to its close request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Closing {
    Close,
    Hide,
    Hold,
}

/// An action this app does not know holds the window: closing could lose what the backend still
/// keeps.
pub(crate) fn decide(action: &CloseAction) -> Closing {
    if *action == CloseAction::CLOSE {
        Closing::Close
    } else if *action == CloseAction::HIDE {
        Closing::Hide
    } else {
        Closing::Hold
    }
}

actions!(
    kira_app,
    [
        /// Asks the backend to quit; it holds the app for what is not saved.
        Quit
    ]
);

/// Close state of a window; its handle lives in the one registry of `kira_core::windows`. An
/// entry exists from the open call on, so a second open of the key does not make a second window.
#[derive(Default)]
struct Entry {
    /// Set while hidden; higher was hidden later.
    hidden: Option<u64>,
    /// A close request is waiting for the backend's answer.
    asking: bool,
    /// A panel over other apps.
    popup: bool,
}

type End = Rc<dyn Fn(&mut App)>;

struct Windows {
    backend: Arc<dyn Backend>,
    slices: Slices,
    boot: Entity<Boot>,
    open: HashMap<String, Entry>,
    hides: u64,
    /// Set once the backend is gone for good: what ends the app.
    end: Option<End>,
}

impl Global for Windows {}

/// Windows open from now on. Once, before the first window.
pub(crate) fn install(backend: Arc<dyn Backend>, boot: Entity<Boot>, slices: Slices, cx: &mut App) {
    OverlayRegistry::install(cx);
    Actions::install(cx);
    cx.set_global(slices.contributions());
    cx.set_global(slices.clone());
    cx.set_global(Windows {
        backend,
        slices,
        boot,
        open: HashMap::new(),
        hides: 0,
        end: None,
    });
    // The Ctrl chord is Linux's: on macOS it belongs to the terminal and the editor.
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    if !cfg!(target_os = "macos") {
        cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);
    }
    // Deferred: the quit may ask in the very window the key was pressed in.
    cx.on_action(|_: &Quit, cx| cx.defer(quit));
}

/// How long after a backend that ended under a quit's report the quit is tried again.
const QUIT_RETRY: Duration = Duration::from_millis(250);

/// The app's quit. While there is a backend it decides, once it has answered what is unsaved; once
/// it is gone this asks for what is unsaved itself.
pub fn quit(cx: &mut App) {
    new_key::dismiss(cx);
    let Some(end) = cx.global::<Windows>().end.clone() else {
        ask_backend_to_quit(cx);
        return;
    };
    let dirty: Vec<(String, usize)> = Registry::keys(cx)
        .into_iter()
        .filter_map(|key| {
            let count = unsaved::dirty_tabs(&key, cx).len();
            (count > 0).then_some((key, count))
        })
        .collect();
    let Some((first, _)) = dirty.first() else {
        end(cx);
        return;
    };
    let count = dirty.iter().map(|(_, count)| count).sum();
    raise(first, cx);
    let Some(handle) = Registry::handle(first, cx) else {
        return;
    };
    let question = unsaved::discard_question(count, cx);
    ask(question, handle.window_id(), cx, move |cx| end(cx));
}

fn ask_backend_to_quit(cx: &mut App) {
    let calls = unsaved::report_all(cx);
    if calls.is_empty() {
        cx.global::<Windows>().backend.quit();
        return;
    }
    cx.spawn(async move |cx| match unsaved::answered(calls).await {
        Ok(()) => cx.update(|cx| {
            let windows = cx.global::<Windows>();
            if windows.end.is_some() {
                quit(cx);
            } else {
                windows.backend.quit();
            }
        }),
        // Tried again: once `give_up` has run, the app asks itself.
        Err(CallError::BackendGone(_)) => {
            cx.background_executor().timer(QUIT_RETRY).await;
            cx.update(quit);
        }
        // Quitting on a count the shell does not have would lose the edits.
        Err(error) => log::error("window", "cannot report unsaved files", Some(&error)),
    })
    .detach();
}

fn report(key: &str, event: WindowEvent, bounds: Option<ReportedBounds>, cx: &App) {
    cx.global::<Windows>().backend.report_window(WindowState {
        event,
        key: key.to_owned(),
        bounds,
        accelerator: String::new(),
    });
}

fn reported(bounds: Bounds<gpui::Pixels>) -> ReportedBounds {
    ReportedBounds {
        x: f64::from(f32::from(bounds.origin.x)),
        y: f64::from(f32::from(bounds.origin.y)),
        width: f64::from(f32::from(bounds.size.width)),
        height: f64::from(f32::from(bounds.size.height)),
    }
}

/// The screens, the primary one first.
fn screens(cx: &App) -> Vec<Screen> {
    let primary = cx.primary_display().map(|display| display.id());
    let mut displays = cx.displays();
    displays.sort_by_key(|display| Some(display.id()) != primary);
    displays
        .iter()
        .map(|display| {
            let origin = platform::display_origin(display.id());
            Screen::new(display.id(), origin, display.visible_bounds())
        })
        .collect()
}

/// The window's rectangle from the primary screen's top left, as the backend stores it.
fn bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    let origin = window
        .display(cx)
        .map(|display| platform::display_origin(display.id()))
        .unwrap_or_default();
    geometry::global(window.bounds(), origin)
}

/// Reports where the window is now.
fn report_moved(key: &str, window: &Window, cx: &mut App) {
    let bounds = Some(reported(bounds(window, cx)));
    report(key, WindowEvent::BOUNDS, bounds, cx);
}

/// Reports the window as open with where it is. A window still opening has nothing to say yet.
fn report_opened(key: &str, cx: &mut App) {
    let bounds = Registry::handle(key, cx).and_then(|handle| {
        handle
            .update(cx, |_, window, cx| reported(bounds(window, cx)))
            .ok()
    });
    if let Some(bounds) = bounds {
        report(key, WindowEvent::OPENED, Some(bounds), cx);
    }
}

/// Where and how the window of `args` opens. A popup is a panel over other apps, with no title bar
/// and one size; every other kind draws its own title bar and has a smallest size.
fn options(args: &WindowOpenArgs, cx: &mut App) -> WindowOptions {
    let stored = args.record.bounds.as_ref().map(|b| {
        Bounds::new(
            point(px(b.x as f32), px(b.y as f32)),
            size(px(b.width as f32), px(b.height as f32)),
        )
    });
    let focused = cx
        .active_window()
        .and_then(|handle| handle.update(cx, |_, window, cx| bounds(window, cx)).ok());
    let (screen, bounds): (Option<DisplayId>, Bounds<Pixels>) =
        geometry::place(&args.kind, stored, focused, &screens(cx));
    let placed = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: screen,
        ..WindowOptions::default()
    };
    if args.kind == WindowKind::POPUP {
        return WindowOptions {
            titlebar: None,
            kind: NativeKind::PopUp,
            is_resizable: false,
            is_minimizable: false,
            ..placed
        };
    }
    WindowOptions {
        // The app draws the title bar; the system keeps its window controls over it, where it
        // puts them by default.
        titlebar: Some(TitlebarOptions {
            title: Some(PRODUCT.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_min_size: Some(geometry::MINIMUM),
        ..placed
    }
}

/// Opens the window of `args.record.key`. A backend that restarted asks for windows that exist:
/// those stay where and as they are and are reported open again. The window shows later; the
/// backend hears `opened` then.
pub fn open(args: &WindowOpenArgs, cx: &mut App) {
    let key = args.record.key.clone();
    if cx.global::<Windows>().open.contains_key(&key) {
        report_opened(&key, cx);
        return;
    }
    let options = options(args, cx);
    let entry = Entry {
        popup: args.kind == WindowKind::POPUP,
        ..Entry::default()
    };
    cx.global_mut::<Windows>().open.insert(key.clone(), entry);
    let boot = cx.global::<Windows>().boot.clone();
    let shell_key = key.clone();
    let opened = cx.open_window(options, move |window, cx| {
        let view = shell(shell_key, boot, window, cx);
        cx.new(|cx| kira_ui::theme::window_root(view, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| {
            Registry::register(&key, handle.into(), cx);
            report_opened(&key, cx);
        }),
        Err(error) => {
            log::error("window", "cannot open the window", Some(&error));
            cx.update(|cx| {
                cx.global_mut::<Windows>().open.remove(&key);
                report(&key, WindowEvent::CLOSED, None, cx);
            });
        }
    })
    .detach();
}

/// The window of an app that could not start: `notice` says why. Closing it, or its quit button,
/// ends the app.
pub fn open_launch_failure(notice: LaunchNotice, cx: &mut App) {
    cx.on_window_closed(|cx, id| {
        if !is_preparing(id, cx) {
            cx.quit();
        }
    })
    .detach();
    open_failure(notice, |cx| cx.quit(), cx);
}

/// The window of a start that takes long, until the first real one.
#[derive(Default)]
struct Preparing {
    window: Option<AnyWindowHandle>,
    /// Kept once it closed, so that its closing is not taken for the app's.
    id: Option<WindowId>,
    over: bool,
}

impl Global for Preparing {}

/// Shows that the data is being prepared. It has no cancel.
pub(crate) fn open_preparing(cx: &mut App) {
    if cx.default_global::<Preparing>().over {
        return;
    }
    let opened = open_small(None, |_| false, || PreparingView, cx);
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => cx.update(|cx| {
            let preparing = cx.default_global::<Preparing>();
            preparing.id = Some(window.window_id());
            preparing.window = Some(window);
            if preparing.over {
                close_preparing(cx);
            }
        }),
        Err(error) => log::error("boot", "cannot open a window", Some(&error)),
    })
    .detach();
}

/// The start ended: the window of the wait goes, or never opens.
pub(crate) fn close_preparing(cx: &mut App) {
    let preparing = cx.default_global::<Preparing>();
    preparing.over = true;
    let Some(window) = preparing.window.take() else {
        return;
    };
    cx.defer(move |cx| {
        // Gone already, with the app.
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}

fn is_preparing(id: WindowId, cx: &App) -> bool {
    cx.try_global::<Preparing>()
        .is_some_and(|preparing| preparing.id == Some(id))
}

struct PreparingView;

impl Render for PreparingView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        preparing(cx)
    }
}

/// The backend ended: a window says why. The others stay, so unsaved text can still be copied.
/// Closing any of them, the button and the quit key go through [`quit`], which calls `end` once
/// nothing unsaved is left to lose.
pub fn give_up(notice: LaunchNotice, end: impl Fn(&mut App) + 'static, cx: &mut App) {
    cx.global_mut::<Windows>().end = Some(Rc::new(end));
    open_failure(notice, |cx| cx.defer(quit), cx);
}

/// A window of the app's own, outside the ones the backend opens: one view under the product's
/// title. `close` answers the window's close button; true lets it close.
pub(crate) fn open_small<V: Render>(
    bounds: Option<WindowBounds>,
    close: impl Fn(&mut App) -> bool + 'static,
    view: impl FnOnce() -> V + 'static,
    cx: &mut App,
) -> Task<anyhow::Result<AnyWindowHandle>> {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(PRODUCT.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        window_bounds: bounds,
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        window.on_window_should_close(cx, move |_, cx| close(cx));
        let view = cx.new(|_| view());
        cx.new(|cx| kira_ui::theme::window_root(view, window, cx))
    });
    cx.spawn(async move |_| Ok(opened.await?.into()))
}

fn open_failure(notice: LaunchNotice, leave: fn(&mut App), cx: &mut App) {
    let opened = open_small(
        None,
        move |cx| {
            leave(cx);
            false
        },
        move || LaunchFailure { notice, leave },
        cx,
    );
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(close_preparing);
        if let Err(error) = opened {
            log::error("boot", "cannot open a window", Some(&error));
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

struct LaunchFailure {
    notice: LaunchNotice,
    leave: fn(&mut App),
}

impl Render for LaunchFailure {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let leave = self.leave;
        launch_failure(&self.notice, move |_, cx| leave(cx), cx)
    }
}

fn shell(key: String, boot: Entity<Boot>, window: &mut Window, cx: &mut App) -> Entity<Shell> {
    let ask = key.clone();
    window.on_window_should_close(cx, move |_, cx| {
        // The close waits for the backend's answer.
        begin_close(&ask, cx);
        false
    });
    close_preparing(cx);
    cx.new(|cx| Shell::new(key, boot, window, cx))
}

/// The content of the window of `key` in a window the caller opened, as the UI specs' host does.
pub fn mount(key: &str, window: &mut Window, cx: &mut App) -> AnyView {
    cx.global_mut::<Windows>()
        .open
        .insert(key.to_owned(), Entry::default());
    let boot = cx.global::<Windows>().boot.clone();
    let view = shell(key.to_owned(), boot, window, cx);
    Registry::register(key, window.window_handle(), cx);
    // Not through `report_opened`: the window cannot be updated from inside its own update.
    let bounds = reported(bounds(window, cx));
    report(key, WindowEvent::OPENED, Some(bounds), cx);
    view.into()
}

/// Brings the window to the front; false when there is none. One still opening counts as there.
pub fn raise(key: &str, cx: &mut App) -> bool {
    let Some(entry) = cx.global_mut::<Windows>().open.get_mut(key) else {
        return false;
    };
    let was_hidden = entry.hidden.take().is_some();
    let popup = entry.popup;
    if let Some(handle) = Registry::handle(key, cx) {
        // The app may be hidden as a whole. A popup comes up alone, over the app in front.
        if !popup {
            cx.activate(true);
        }
        handle
            .update(cx, |_, window, _| window.activate_window())
            .ok();
    }
    if was_hidden {
        report(key, WindowEvent::SHOWN, None, cx);
    }
    report_opened(key, cx);
    true
}

/// The Dock icon was clicked with no window on screen: raises the window hidden last, else a main
/// one. False when there is neither, which leaves opening one to the backend.
pub fn reopen(cx: &mut App) -> bool {
    let open = &cx.global::<Windows>().open;
    let latest = open
        .iter()
        .filter(|(_, entry)| entry.hidden.is_some())
        .max_by_key(|(_, entry)| entry.hidden)
        .map(|(key, _)| key.clone())
        .or_else(|| {
            open.keys()
                .filter(|key| Registry::role(key, cx) == Some(WindowRole::Main))
                .min()
                .cloned()
        });
    latest.is_some_and(|key| raise(&key, cx))
}

pub fn set_title(key: &str, title: &str, cx: &mut App) -> bool {
    let Some(handle) = Registry::handle(key, cx) else {
        return false;
    };
    handle
        .update(cx, |_, window, _| window.set_window_title(title))
        .is_ok()
}

/// A close request from the backend; false when there is no such window.
pub fn request_close(key: &str, cx: &mut App) -> bool {
    if !cx.global::<Windows>().open.contains_key(key) {
        return false;
    }
    begin_close(key, cx);
    true
}

/// Close window where no frame serves it: still booting, boot failed, a popup, or the window that
/// says the backend is gone.
pub(crate) fn close_unframed(window: AnyWindowHandle, cx: &mut App) {
    if let Some(key) = Registry::key_of(window.window_id(), cx) {
        begin_close(&key, cx);
    } else if cx.global::<Windows>().end.is_some() {
        cx.defer(quit);
    }
}

/// Reports `closing` and does what the backend answers. Unsaved edits are answered for first.
fn begin_close(key: &str, cx: &mut App) {
    let dirty = unsaved::dirty_tabs(key, cx).len();
    let windows = cx.global_mut::<Windows>();
    // Nobody answers a close any more: it asks to leave the app.
    if windows.end.is_some() {
        cx.defer(quit);
        return;
    }
    let Some(entry) = windows.open.get_mut(key) else {
        return;
    };
    if std::mem::replace(&mut entry.asking, true) {
        return;
    }
    let backend = windows.backend.clone();
    let key = key.to_owned();
    let first = if dirty == 0 {
        Ok(backend.request_close(&key))
    } else {
        Err(unsaved::report(&key, dirty, cx))
    };
    cx.spawn(async move |cx| {
        let answer = match first {
            Ok(answer) => answer.await,
            Err(told) => match told.await {
                Ok(()) => backend.request_close(&key).await,
                Err(error) => Err(error),
            },
        };
        cx.update(|cx| {
            if let Some(entry) = cx.global_mut::<Windows>().open.get_mut(&key) {
                entry.asking = false;
            }
            match answer {
                Ok(answer) => apply(&key, decide(&answer.action), cx),
                Err(error) => log::warn("window", "no answer to a close request", Some(&error)),
            }
        })
    })
    .detach();
}

fn apply(key: &str, closing: Closing, cx: &mut App) {
    let Some(handle) = Registry::handle(key, cx) else {
        return;
    };
    match closing {
        Closing::Close => {
            // The release of the shell view reports `closed` and drops the entry.
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
        Closing::Hide => {
            let windows = cx.global_mut::<Windows>();
            if let Some(entry) = windows.open.get_mut(key) {
                windows.hides += 1;
                entry.hidden = Some(windows.hides);
            }
            handle
                .update(cx, |_, window, cx| platform::hide(window, cx))
                .ok();
            report(key, WindowEvent::HIDDEN, None, cx);
        }
        Closing::Hold => {}
    }
}

/// The content of every window: the failure screen, or the frame once the window's boot is done.
struct Shell {
    key: String,
    boot: Entity<Boot>,
    hosts: Vec<AnyView>,
    overlays: WindowOverlays,
    _unsaved: Option<Entity<unsaved::Unsaved>>,
    window_boot: Option<Entity<WindowBoot>>,
    frame: Option<AnyView>,
    _subscriptions: Vec<Subscription>,
    _commands: Vec<Registration>,
}

impl Shell {
    fn new(key: String, boot: Entity<Boot>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let overlays = WindowOverlays::new(cx);
        let id = window.window_handle().window_id();
        OverlayRegistry::register(id, overlays.clone(), cx);
        let hosts = Self::hosts(&overlays, window, cx);
        let mut subscriptions = vec![cx.observe_in(&boot, window, |this, _, window, cx| {
            this.advance(window, cx);
            cx.notify();
        })];
        // A boot that failed while the backend was down runs again with the new one.
        subscriptions.push({
            let weak = cx.weak_entity();
            hub::on_resync(cx, move |cx| {
                weak.update(cx, |this: &mut Self, cx| {
                    this.boot.update(cx, |boot, cx| boot.retry(cx));
                    if let Some(window_boot) = &this.window_boot {
                        window_boot.update(cx, |boot, cx| boot.retry(cx));
                    }
                })
                .ok();
            })
        });
        subscriptions.push({
            let key = key.clone();
            cx.observe_window_activation(window, move |_, window, cx| {
                let event = if window.is_window_active() {
                    // Coming back from sleep: ages and "just now" read the clock.
                    Clock::check_drift(cx);
                    WindowEvent::FOCUSED
                } else {
                    WindowEvent::BLURRED
                };
                report(&key, event, None, cx);
            })
        });
        subscriptions.push({
            let key = key.clone();
            cx.observe_window_bounds(window, move |_, window, cx| report_moved(&key, window, cx))
        });
        // On macOS a jump to another display calls the bounds observers before `window.display`
        // follows.
        subscriptions.push({
            let key = key.clone();
            cx.observe_window_display(window, move |_, window, cx| report_moved(&key, window, cx))
        });
        subscriptions.push({
            let key = key.clone();
            cx.on_release(move |_, cx| {
                OverlayRegistry::unregister(id, cx);
                TabStores::unregister(&key, cx);
                cx.global_mut::<Windows>().open.remove(&key);
                Registry::unregister(&key, cx);
                per_window::forget_window(&key, cx);
                report(&key, WindowEvent::CLOSED, None, cx);
            })
        });
        let mut shell = Self {
            key,
            boot,
            hosts,
            _unsaved: None,
            overlays,
            window_boot: None,
            frame: None,
            _subscriptions: subscriptions,
            _commands: Vec::new(),
        };
        shell.advance(window, cx);
        shell
    }

    /// The layers over the frame, from the window's own models.
    fn hosts(
        overlays: &WindowOverlays,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyView> {
        let confirm = {
            let (dialog, layers) = (overlays.confirm.clone(), overlays.layers.clone());
            cx.new(|cx| ConfirmHost::new(dialog, layers, window, cx))
        };
        let menu = {
            let (menu, layers) = (overlays.menu.clone(), overlays.layers.clone());
            cx.new(|cx| MenuHost::new(menu, layers, window, cx))
        };
        let palette = {
            let (palette, layers) = (overlays.palette.clone(), overlays.layers.clone());
            cx.new(|cx| PaletteHost::new(palette, layers, window, cx))
        };
        let toasts = {
            let toasts = overlays.toasts.clone();
            let corner = overlays.corner.clone();
            cx.new(|cx| ToastHost::new(toasts, corner, cx))
        };
        update::ensure_poll(cx);
        let update = {
            let (dialog, layers) = (overlays.update.clone(), overlays.layers.clone());
            cx.new(|cx| UpdateView::new(dialog, layers, window, cx))
        };
        vec![
            confirm.into(),
            menu.into(),
            palette.into(),
            toasts.into(),
            update.into(),
        ]
    }

    /// Takes the next step once the one before it is done: the window's boot after the app's,
    /// the frame after the window's boot.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.window_boot.is_none() && *self.boot.read(cx).status() == BootStatus::Ready {
            let kinds = cx.global::<Windows>().slices.tab_kinds();
            let key = self.key.clone();
            let releases = Rc::new(cx.global::<Contributions>().repo_releases.clone());
            let window_boot = cx.new(|cx| WindowBoot::new(key, kinds, releases, cx));
            self._subscriptions
                .push(cx.observe_in(&window_boot, window, |this, _, window, cx| {
                    this.advance(window, cx);
                    cx.notify();
                }));
            self.window_boot = Some(window_boot);
        }
        let Some(window_boot) = self.window_boot.clone() else {
            return;
        };
        let state = window_boot.read(cx);
        if let Some(identity) = state.identity() {
            // The role is known before tabs load; a window registered later is told by the
            // next change of the boot.
            Registry::set_role(&self.key, identity.role, cx);
        }
        let state = window_boot.read(cx);
        if self.frame.is_none()
            && *state.status() == BootStatus::Ready
            && let Some(stores) = state.stores().cloned()
        {
            let win = SliceWindow {
                key: self.key.clone(),
                stores,
            };
            self.build_frame(win, window, cx);
        }
    }

    /// The frame and what the slices add to the window, once its stores exist.
    fn build_frame(&mut self, win: SliceWindow, window: &mut Window, cx: &mut Context<Self>) {
        let slices = cx.global::<Windows>().slices.clone();
        // The capture popup has no chords, menu or layers: only its content.
        if win.role(cx) == WindowRole::Capture {
            if let Some(content) = slices.window_content(&win, window, cx) {
                let hosts = Vec::new();
                self.frame = Some(cx.new(|_| ContentWindow { content, hosts }).into());
            }
            return;
        }
        let mut commands = slices.register_commands(&win, window, cx);
        commands.extend(shell_commands(&win, &slices, &self.overlays, window, cx));
        self._commands = commands;
        self._subscriptions
            .extend(menu_events(&win, window.window_handle(), cx));
        if win.role(cx) == WindowRole::OpenedFiles {
            self._subscriptions.push(kira_core::opened::follow_arrivals(
                &win.stores.tabs,
                &win.key,
                cx,
            ));
        }
        // Layers of one priority paint in tree order: confirm, menu and toasts go over a slice's
        // dialog.
        let unsaved = unsaved::Unsaved::watch(&win, window, cx);
        self._unsaved = Some(unsaved);
        let mut hosts = slices.window_hosts(&win, window, cx);
        hosts.extend(self.hosts.iter().cloned());
        let content = match win.role(cx) {
            WindowRole::Main => None,
            _ => slices.window_content(&win, window, cx),
        };
        self.frame = Some(match content {
            Some(content) => cx.new(|_| ContentWindow { content, hosts }).into(),
            None => {
                let menu = self.overlays.menu.clone();
                cx.new(|cx| WorkbenchFrameView::new(win, slices, menu, hosts, window, cx))
                    .into()
            }
        });
    }
}

/// A window a slice draws whole, under the window's layers.
struct ContentWindow {
    content: AnyView,
    hosts: Vec<AnyView>,
}

impl Render for ContentWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(self.content.clone())
            .children(self.hosts.iter().cloned())
    }
}

/// The chords the shell itself serves: the palette, the two panels, the tab commands, the update
/// check and closing the window.
fn shell_commands(
    win: &SliceWindow,
    slices: &Slices,
    overlays: &WindowOverlays,
    window: &Window,
    cx: &App,
) -> [Registration; 8] {
    let check_updates = {
        let dialog = overlays.update.clone();
        move |_: &mut Window, cx: &mut App| {
            dialog.update(cx, |dialog, cx| dialog.check_for_updates(cx));
        }
    };
    let close_window = {
        let key = win.key.clone();
        move |_: &mut Window, cx: &mut App| {
            request_close(&key, cx);
        }
    };
    let palette = {
        let (win, slices, palette) = (win.clone(), slices.clone(), overlays.palette.clone());
        move |_: &mut Window, cx: &mut App| {
            let commands = slices.palette_commands(&win, cx);
            palette.update(cx, |palette, cx| {
                palette.set_commands(commands, cx);
                palette.toggle(cx);
            });
        }
    };
    let (project, operations) = (win.stores.layout.clone(), win.stores.layout.clone());
    // The chords and menu items that act on the visible workspace's tabs.
    let tab = |id: ShortcutId, act: fn(&mut TabsStore, &str, &mut Context<TabsStore>)| {
        let (tabs, workspace) = (win.stores.tabs.clone(), win.stores.workspace.clone());
        Commands::register(
            window,
            id,
            move |_, cx| {
                let key = workspace.read(cx).visible_workspace(cx);
                tabs.update(cx, |tabs, cx| act(tabs, &key, cx));
            },
            cx,
        )
    };
    let next = tab(ShortcutId::TabNext, |t, key, cx| t.step_tab(key, 1, cx));
    let previous = tab(ShortcutId::TabPrev, |t, key, cx| t.step_tab(key, -1, cx));
    let close = tab(ShortcutId::TabClose, |t, key, cx| {
        t.close_active_tab(key, cx)
    });
    [
        next,
        previous,
        close,
        Commands::register(window, ShortcutId::AppCheckForUpdates, check_updates, cx),
        Commands::register(window, ShortcutId::WindowClose, close_window, cx),
        Commands::register(window, ShortcutId::ViewCommandPalette, palette, cx),
        Commands::register(
            window,
            ShortcutId::ViewToggleProjectPanel,
            move |_, cx| project.update(cx, |s, cx| s.toggle_project_panel(cx)),
            cx,
        ),
        Commands::register(
            window,
            ShortcutId::ViewToggleOperationsPanel,
            move |_, cx| operations.update(cx, |s, cx| s.toggle_operations_panel(cx)),
            cx,
        ),
    ]
}

/// Menu commands arriving as events, run in the window each is for. The menu bar dispatches
/// `Shortcut` itself; the shared UI specs drive these channels.
fn menu_events(win: &SliceWindow, handle: AnyWindowHandle, cx: &mut App) -> [Subscription; 13] {
    let run = |channel: Channel<()>, id: ShortcutId, cx: &mut App| {
        let key = win.key.clone();
        hub::subscribe(channel, cx, move |push, cx| {
            if push.reaches(&key, handle, cx) {
                Commands::run(handle, id, cx);
            }
        })
    };
    // A searchable panel holding the focus takes Find; the view does otherwise.
    let find = {
        let key = win.key.clone();
        hub::subscribe(MENU_VIEW_FIND, cx, move |push, cx| {
            if !push.reaches(&key, handle, cx) {
                return;
            }
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        if window.is_action_available(&FindInPanel, cx) {
                            window.dispatch_action(Box::new(FindInPanel), cx);
                        } else {
                            Commands::run(handle, ShortcutId::ViewFind, cx);
                        }
                    })
                    .ok();
            });
        })
    };
    [
        run(MENU_CHECK_FOR_UPDATES, ShortcutId::AppCheckForUpdates, cx),
        find,
        run(MENU_COMMAND_PALETTE, ShortcutId::ViewCommandPalette, cx),
        run(MENU_REVIEW_CODE, ShortcutId::AdeReviewCode, cx),
        run(MENU_TAB_NEXT, ShortcutId::TabNext, cx),
        run(MENU_TAB_PREV, ShortcutId::TabPrev, cx),
        run(MENU_TAB_CLOSE, ShortcutId::TabClose, cx),
        run(MENU_NEW, ShortcutId::AppNew, cx),
        run(MENU_NEW_ALTERNATE, ShortcutId::AppNewAlternate, cx),
        run(MENU_IMPORT, ShortcutId::AppImport, cx),
        run(MENU_API_ENVIRONMENTS, ShortcutId::AppEnvironments, cx),
        run(
            MENU_TOGGLE_PROJECT_PANEL,
            ShortcutId::ViewToggleProjectPanel,
            cx,
        ),
        run(
            MENU_TOGGLE_OPERATIONS_PANEL,
            ShortcutId::ViewToggleOperationsPanel,
            cx,
        ),
    ]
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let failure = match self.boot.read(cx).status() {
            BootStatus::Failed { error, .. } => {
                let boot = self.boot.clone();
                Some((
                    error.clone(),
                    Box::new(move |cx: &mut App| boot.update(cx, |b, cx| b.retry(cx))) as Retry,
                ))
            }
            _ => self.window_boot.as_ref().and_then(|window_boot| {
                let BootStatus::Failed { error, .. } = window_boot.read(cx).status() else {
                    return None;
                };
                let window_boot = window_boot.clone();
                Some((
                    error.clone(),
                    Box::new(move |cx: &mut App| window_boot.update(cx, |b, cx| b.retry(cx)))
                        as Retry,
                ))
            }),
        };
        if let Some((error, retry)) = failure {
            return boot_failure(PRODUCT, error, move |_, cx| retry(cx), cx).into_any_element();
        }
        match &self.frame {
            Some(frame) => div()
                .size_full()
                .child(frame.clone())
                .child(announce::region(cx))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

type Retry = Box<dyn Fn(&mut App)>;

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use gpui::TestAppContext;
    use kira_backend::fake::Fake;
    use kira_core::persisted::{MemoryStorage, Persisted};
    use kira_wire::appstorage::WindowRecord;

    use super::*;

    #[test]
    fn only_the_known_answers_close_or_hide() {
        assert_eq!(decide(&CloseAction::CLOSE), Closing::Close);
        assert_eq!(decide(&CloseAction::HIDE), Closing::Hide);
        assert_eq!(decide(&CloseAction::HELD), Closing::Hold);
        assert_eq!(decide(&CloseAction("later".into())), Closing::Hold);
    }

    pub(crate) const KEY: &str = "main";

    pub(crate) fn start(cx: &mut TestAppContext) -> Arc<Fake> {
        let fake = Fake::new();
        start_over(&fake, cx);
        fake
    }

    /// The app over `fake`, whose answers are set up first.
    pub(crate) fn start_over(fake: &Arc<Fake>, cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Clock::install_system(cx);
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
            crate::start(fake.clone(), cx);
        });
    }

    pub(crate) fn open_main(cx: &mut TestAppContext) {
        open_key(KEY, cx);
    }

    pub(crate) fn open_key(key: &str, cx: &mut TestAppContext) {
        let args = WindowOpenArgs {
            kind: WindowKind::NORMAL,
            record: WindowRecord {
                key: key.into(),
                ..WindowRecord::default()
            },
        };
        cx.update(|cx| open(&args, cx));
        cx.run_until_parked();
    }

    fn reports(fake: &Fake, event: WindowEvent) -> Vec<WindowState> {
        let mut states = fake.windows();
        states.retain(|state| state.event == event);
        states
    }

    #[gpui::test]
    fn a_hidden_window_comes_back_under_its_key(cx: &mut TestAppContext) {
        let fake = start(cx);
        open_main(cx);
        assert!(reports(&fake, WindowEvent::OPENED)[0].bounds.is_some());

        fake.set_close_action(CloseAction::HIDE);
        assert!(cx.update(|cx| request_close(KEY, cx)));
        cx.run_until_parked();
        assert_eq!(reports(&fake, WindowEvent::HIDDEN).len(), 1);

        assert!(cx.update(reopen));
        cx.run_until_parked();
        assert_eq!(reports(&fake, WindowEvent::SHOWN).len(), 1);
        let opened = reports(&fake, WindowEvent::OPENED);
        assert_eq!(opened.len(), 2);
        assert!(opened.iter().all(|s| s.key == KEY && s.bounds.is_some()));

        // A second open of the key makes no second window.
        open_main(cx);
        assert_eq!(cx.update(|cx| Registry::keys(cx)), [KEY]);
        assert_eq!(reports(&fake, WindowEvent::OPENED).len(), 3);
    }

    #[gpui::test]
    fn the_quit_chord_asks_the_backend(cx: &mut TestAppContext) {
        let fake = start(cx);
        open_main(cx);
        let window = cx
            .update(|cx| Registry::handle(KEY, cx))
            .expect("the window is open");
        cx.simulate_keystrokes(window, "cmd-q");
        assert_eq!(fake.quits(), 1);
    }
}
