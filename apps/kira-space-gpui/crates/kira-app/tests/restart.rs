//! What a replaced backend costs the app, over a fake one.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext as _, Entity, TestAppContext, UpdateGlobal as _};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::relay::{QUIT_HELD, REOPENED, RESTARTED};
use kira_core::clock::Clock;
use kira_core::persisted::{MemoryStorage, Persisted};
use kira_core::tabs::access::TabStores;
use kira_core::tabs::buffers::FileBuffers;
use kira_core::tabs::kinds::LOCAL_FILE;
use kira_core::tabs::store::TabsStore;
use kira_core::terminals::{Launch, Status, TerminalStore};
use kira_core::windows::{WindowIdentity, WindowRole, Windows};
use kira_wire::Json;
use kira_wire::appstorage::WindowRecord;
use kira_wire::bridge::TERMINAL_SERVICE_OPEN;
use kira_wire::hostcall::{WindowEvent, WindowKind, WindowOpenArgs};
use kira_wire::model::TabRecord;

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

#[gpui::test]
fn a_restart_ends_terminals_and_closes_what_only_the_old_backend_held(cx: &mut TestAppContext) {
    let fake = Fake::new();
    fake.hold(TERMINAL_SERVICE_OPEN);
    cx.update(|cx| start(&fake, cx));
    let roles = [
        ("main", WindowRole::Main),
        ("popup", WindowRole::Capture),
        ("files", WindowRole::OpenedFiles),
        ("task", WindowRole::TaskFiles),
    ];
    for (key, _) in roles {
        cx.update(|cx| open_window(key, cx));
        cx.run_until_parked();
    }
    let store = cx.update(|cx| {
        for (key, role) in roles {
            Windows::set_role(key, role, cx);
        }
        let store = TerminalStore::shared(cx);
        let launch = Launch {
            tab_id: "t".into(),
            cwd: "/x".into(),
            window_key: "main".into(),
            ..Launch::default()
        };
        store.update(cx, |store, cx| store.open(launch, cx));
        store
    });
    cx.run_until_parked();
    let status = |cx: &mut TestAppContext| {
        store.read_with(cx, |store, _| store.session("t").map(|s| s.status))
    };
    assert_eq!(status(cx), Some(Status::Starting));
    let open = |cx: &mut TestAppContext| cx.update(|cx| Windows::keys(cx));

    assert!(fake.publish(RESTARTED, &()).is_ok());
    cx.run_until_parked();
    assert_eq!(status(cx), Some(Status::Failed));
    assert_eq!(open(cx), ["files", "main", "task"]);

    assert!(fake.publish(REOPENED, &"files".to_owned()).is_ok());
    cx.run_until_parked();
    assert_eq!(open(cx), ["main", "task"]);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(open(cx), ["main"]);
}

/// An app over `fake` with its one window, `main`.
fn started(fake: &Arc<Fake>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(fake, cx);
        open_window("main", cx);
    });
    cx.run_until_parked();
}

/// Both ways a quit reaches the app without the old backend: held during the outage, and after
/// the relay gave up.
#[gpui::test]
fn a_quit_waits_for_what_is_unsaved(cx: &mut TestAppContext) {
    let fake = Fake::new();
    started(&fake, cx);
    let buffers = cx.update(|cx| dirty_file("main", cx));

    fake.answer_later();
    assert!(fake.publish(QUIT_HELD, &()).is_ok());
    cx.run_until_parked();
    assert_eq!(fake.quits(), 0, "the count is not answered yet");
    for call in fake.open_calls() {
        assert!(fake.answer(call, Ok(Json::Null)));
    }
    cx.run_until_parked();
    assert_eq!(fake.quits(), 1);

    let ended = Rc::new(Cell::new(false));
    let end = ended.clone();
    cx.update(|cx| kira_app::window::give_up("gone".into(), move |_| end.set(true), cx));
    cx.run_until_parked();
    cx.update(kira_app::window::quit);
    cx.run_until_parked();
    assert!(!ended.get(), "it asks first");
    cx.update(|cx| buffers.update(cx, |buffers, cx| buffers.set_dirty("f", false, cx)));
    cx.update(kira_app::window::quit);
    cx.run_until_parked();
    assert!(ended.get());
    assert_eq!(fake.quits(), 1);
}

/// A quit or close right after the swap, before the app heard of it, reaches the new backend only
/// once it answered what is unsaved.
#[gpui::test]
fn a_quit_and_a_close_wait_for_the_unsaved_answers(cx: &mut TestAppContext) {
    let fake = Fake::new();
    started(&fake, cx);
    cx.update(|cx| dirty_file("main", cx));

    fake.answer_later();
    assert!(fake.publish(RESTARTED, &()).is_ok());
    cx.update(kira_app::window::quit);
    assert!(cx.update(|cx| kira_app::window::request_close("main", cx)));
    cx.run_until_parked();
    let closing = |fake: &Fake| {
        let reports = fake.windows();
        reports
            .iter()
            .filter(|report| report.event == WindowEvent::CLOSING)
            .count()
    };
    assert_eq!((fake.quits(), closing(&fake)), (0, 0));

    for call in fake.open_calls() {
        assert!(fake.answer(call, Ok(Json::Null)));
    }
    cx.run_until_parked();
    assert_eq!((fake.quits(), closing(&fake)), (1, 1));
}
