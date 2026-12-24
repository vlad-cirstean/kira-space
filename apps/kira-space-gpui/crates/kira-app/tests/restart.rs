//! What a replaced backend costs the app, over a fake one.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{TestAppContext, UpdateGlobal as _};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::relay::{REOPENED, RESTARTED};
use kira_core::clock::Clock;
use kira_core::persisted::{MemoryStorage, Persisted};
use kira_core::terminals::{Launch, Status, TerminalStore};
use kira_core::windows::{WindowRole, Windows};
use kira_wire::appstorage::WindowRecord;
use kira_wire::bridge::TERMINAL_SERVICE_OPEN;
use kira_wire::hostcall::{WindowKind, WindowOpenArgs};

#[gpui::test]
fn a_restart_ends_terminals_and_closes_what_only_the_old_backend_held(cx: &mut TestAppContext) {
    let fake = Fake::new();
    fake.hold(TERMINAL_SERVICE_OPEN);
    cx.update(|cx| {
        gpui_component::init(cx);
        Clock::install_system(cx);
        Persisted::set_global(cx, Persisted(Rc::new(MemoryStorage::new(BTreeMap::new()))));
        kira_app::start(fake.clone() as Arc<dyn Backend>, cx);
    });
    let roles = [
        ("main", WindowRole::Main),
        ("popup", WindowRole::Capture),
        ("files", WindowRole::OpenedFiles),
        ("task", WindowRole::TaskFiles),
    ];
    for (key, _) in roles {
        let args = WindowOpenArgs {
            kind: WindowKind::NORMAL,
            record: WindowRecord {
                key: key.into(),
                ..WindowRecord::default()
            },
        };
        cx.update(|cx| kira_app::window::open(&args, cx));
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
