//! What a replaced data program costs the app, and what a quit waits for, over a fake backend.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, AppContext as _, Entity, TestAppContext, UpdateGlobal as _};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::relay::{DATA_LOST, DATA_RESTARTED};
use kira_core::clock::Clock;
use kira_core::persisted::{MemoryStorage, Persisted};
use kira_core::tabs::access::TabStores;
use kira_core::tabs::buffers::FileBuffers;
use kira_core::tabs::kinds::LOCAL_FILE;
use kira_core::tabs::store::TabsStore;
use kira_core::terminals::{Launch, Status, TerminalStore};
use kira_core::view::boot_failure::LaunchNotice;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::windows::{WindowIdentity, WindowRole, Windows};
use kira_studio::Connections;
use kira_wire::appstorage::WindowRecord;
use kira_wire::bridge::TERMINAL_SERVICE_OPEN;
use kira_wire::hostcall::{WindowKind, WindowOpenArgs};
use kira_wire::model::{ConnectionState, TabRecord};

fn start(fake: &Arc<Fake>, cx: &mut App) {
    gpui_component::init(cx);
    Clock::install_system(cx);
    Persisted::set_global(cx, Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
    kira_app::start(fake.clone() as Arc<dyn Backend>, cx);
}

fn open_window(key: &str, cx: &mut App) {
    let args = WindowOpenArgs {
        kind: WindowKind::NORMAL,
        record: WindowRecord {
            key: key.into(),
            ..WindowRecord::default()
        },
    };
    kira_app::window::open(&args, cx);
}

/// One local file with unsaved edits in the window of `key`.
fn dirty_file(key: &str, cx: &mut App) -> Entity<FileBuffers> {
    let identity = WindowIdentity::new(key, WindowRole::Main);
    let tabs = cx.new(|cx| TabsStore::new(identity, Vec::new(), cx));
    let file = TabRecord {
        id: "f".into(),
        kind: LOCAL_FILE.into(),
        ..TabRecord::default()
    };
    tabs.update(cx, |tabs, cx| tabs.apply_listed(vec![file], cx));
    TabStores::register(key, tabs, cx);
    let buffers = FileBuffers::shared(cx);
    buffers.update(cx, |buffers, cx| buffers.set_dirty("f", true, cx));
    buffers
}

/// The titles the toasts of every window show.
fn toasts(cx: &mut App) -> Vec<String> {
    let mut shown = Vec::new();
    for window in cx.windows() {
        if let Some(overlays) = OverlayRegistry::of(window.window_id(), cx) {
            let toasts = overlays.toasts.read(cx);
            shown.extend(toasts.visible().iter().map(|toast| toast.title.to_string()));
        }
    }
    shown
}

#[gpui::test]
fn a_data_restart_ends_live_connections_and_nothing_else(cx: &mut TestAppContext) {
    let fake = Fake::new();
    fake.hold(TERMINAL_SERVICE_OPEN);
    cx.update(|cx| start(&fake, cx));
    for key in ["main", "files"] {
        cx.update(|cx| open_window(key, cx));
        cx.run_until_parked();
    }
    let (terminals, connections) = cx.update(|cx| {
        Windows::set_role("files", WindowRole::OpenedFiles, cx);
        let terminals = TerminalStore::shared(cx);
        let launch = Launch {
            tab_id: "t".into(),
            cwd: "/x".into(),
            window_key: "main".into(),
            ..Launch::default()
        };
        terminals.update(cx, |store, cx| store.open(launch, cx));
        let connections = Connections::shared(cx);
        connections.update(cx, |store, cx| {
            store.hydrate(cx).detach();
            store.apply(ConnectionState {
                connection_id: "c".into(),
                status: "connected".into(),
                ..ConnectionState::default()
            });
        });
        (terminals, connections)
    });
    cx.run_until_parked();
    cx.update(|cx| {
        connections.update(cx, |store, _| {
            store.apply(ConnectionState {
                connection_id: "c".into(),
                status: "connected".into(),
                ..ConnectionState::default()
            });
        });
    });
    let before = cx.update(toasts).len();

    assert!(fake.publish(DATA_RESTARTED, &()).is_ok());
    cx.run_until_parked();

    terminals.read_with(cx, |store, _| {
        assert_eq!(store.session("t").map(|s| s.status), Some(Status::Starting));
    });
    assert_eq!(cx.update(|cx| Windows::keys(cx)), ["files", "main"]);
    connections.read_with(cx, |store, _| assert_eq!(store.status("c"), "disconnected"));
    let shown = cx.update(toasts);
    assert_eq!(shown.len(), before + 1, "{shown:?}");
    assert!(
        shown.iter().any(|title| title.contains("restarted")),
        "{shown:?}"
    );

    assert!(fake.publish(DATA_LOST, &()).is_ok());
    cx.run_until_parked();
    let shown = cx.update(toasts);
    assert!(
        shown.iter().any(|title| title.contains("keeps stopping")),
        "{shown:?}"
    );
    assert_eq!(cx.update(|cx| Windows::keys(cx)), ["files", "main"]);
}

/// An app over `fake` with its one window, `main`.
fn started(fake: &Arc<Fake>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(fake, cx);
        open_window("main", cx);
    });
    cx.run_until_parked();
}

/// Once the backend is gone, a quit waits for what is unsaved before the app ends itself.
#[gpui::test]
fn a_quit_waits_for_what_is_unsaved(cx: &mut TestAppContext) {
    let fake = Fake::new();
    started(&fake, cx);
    let buffers = cx.update(|cx| dirty_file("main", cx));

    let ended = Rc::new(Cell::new(false));
    let end = ended.clone();
    let notice = LaunchNotice {
        title: "gone".into(),
        body: "gone".into(),
        details: "gone".into(),
    };
    cx.update(|cx| kira_app::window::give_up(notice, move |_| end.set(true), cx));
    cx.run_until_parked();
    cx.update(kira_app::window::quit);
    cx.run_until_parked();
    assert!(!ended.get(), "it asks first");
    cx.update(|cx| buffers.update(cx, |buffers, cx| buffers.set_dirty("f", false, cx)));
    cx.update(kira_app::window::quit);
    cx.run_until_parked();
    assert!(ended.get());
    assert_eq!(fake.quits(), 0);
}
