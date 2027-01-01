//! The router over a real backend: fake windows and host calls, settings on a fresh database.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::{Notes, Opened, Pending, PromptsService, Router, Windows};
use kira_backend::Backend;
use kira_backend::fake::FakeHost;
use kira_base::clock::ManualClock;
use kira_base::sync::lock;
use kira_service::testkit;
use kira_service::{BoxFuture, Ctx, Service, ServiceError};
use kira_svc_settings::{Block, SettingsService};
use kira_svc_store::{Db, steps, testkit as store};
use kira_wire::door;
use kira_wire::hostcall::{self, Empty, Notification};
use kira_wire::prompts::{Kind, Routed};
use serde::Deserialize;
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(5);

struct NoBlock;

impl Block for NoBlock {
    fn check<'a>(
        &'a self,
        _: &'a Ctx,
        _: door::ExecSettings,
    ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>> {
        Box::pin(async { Ok(door::ExecVerdict::default()) })
    }

    fn changed<'a>(
        &'a self,
        _: &'a Ctx,
        _: door::Settings,
    ) -> BoxFuture<'a, Result<(), ServiceError>> {
        Box::pin(async { Ok(()) })
    }
}

/// Windows by key with their order. `reopen` opens `reopened`, after `gate` when one is set.
#[derive(Default)]
struct Screen {
    open: Arc<Mutex<BTreeMap<String, i64>>>,
    focused: Mutex<String>,
    focus: Mutex<Vec<String>>,
    reopens: AtomicUsize,
    gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Screen {
    fn add(&self, key: &str, order: i64) {
        lock(&self.open).insert(key.to_owned(), order);
    }

    fn drop_window(&self, key: &str) {
        lock(&self.open).remove(key);
    }

    fn focus_of(&self) -> Vec<String> {
        lock(&self.focus).clone()
    }
}

impl Windows for Screen {
    fn registered(&self, key: &str) -> bool {
        lock(&self.open).contains_key(key)
    }

    fn main(&self) -> Option<String> {
        lock(&self.open)
            .iter()
            .min_by_key(|(key, order)| (**order, (*key).clone()))
            .map(|(key, _)| key.clone())
    }

    fn focused(&self, key: &str) -> bool {
        *lock(&self.focused) == key
    }

    fn focus(&self, key: &str) {
        lock(&self.focus).push(key.to_owned());
    }

    fn reopen(&self) -> BoxFuture<'static, Option<String>> {
        self.reopens.fetch_add(1, Ordering::SeqCst);
        let gate = lock(&self.gate).take();
        let open = self.open.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.recv_timeout(WAIT).ok();
            }
            lock(&open).insert("reopened".to_owned(), 0);
            Some("reopened".to_owned())
        })
    }
}

#[derive(Debug, PartialEq)]
enum Sent {
    Show(Notification),
    Clear(String),
}

struct Rig {
    backend: Arc<dyn Backend>,
    ctx: Ctx,
    screen: Arc<Screen>,
    router: Arc<Router>,
    notes: Arc<Notes>,
    clock: Arc<ManualClock>,
    sent: mpsc::Receiver<Sent>,
}

impl Rig {
    fn new() -> Self {
        Self::with(|_| {}, Duration::ZERO)
    }

    /// `before` runs on the router before the backend starts; the first note shown takes `slow`.
    fn with(before: impl FnOnce(&Router), slow: Duration) -> Self {
        let db = Db::new(store::fresh(steps::KIRA).unwrap());
        let loaded = db.blocking_read(kira_svc_settings::load).unwrap();
        let settings = SettingsService::new(db, loaded, Arc::new(NoBlock));
        let screen = Arc::new(Screen::default());
        let notes = Notes::new();
        let clock = ManualClock::new();
        let router = Router::new(
            screen.clone(),
            notes.clone(),
            settings.clone(),
            clock.clone(),
        );
        before(&router);
        let (backend, ctx) = testkit::start(vec![
            settings as Arc<dyn Service>,
            PromptsService::new(router.clone()),
        ])
        .unwrap();

        let (to, sent) = mpsc::channel();
        let host = Arc::new(FakeHost::default());
        let shows = to.clone();
        let slow = Mutex::new(slow);
        host.on(hostcall::NOTIFY_SHOW, move |note| {
            let wait = std::mem::take(&mut *lock(&slow));
            std::thread::sleep(wait);
            shows.send(Sent::Show(note)).ok();
            Ok(Empty::default())
        });
        host.on(hostcall::NOTIFY_CLEAR, move |args| {
            to.send(Sent::Clear(args.id)).ok();
            Ok(Empty::default())
        });
        backend.serve_host(host);
        Self {
            backend,
            ctx,
            screen,
            router,
            notes,
            clock,
            sent,
        }
    }

    /// The notes sent since the last call. A marker through the same lane ends the wait.
    fn notes_sent(&self) -> Vec<Sent> {
        self.notes.clear("mark");
        let mut out = Vec::new();
        loop {
            match self.sent.recv_timeout(WAIT).unwrap() {
                Sent::Clear(id) if id == "mark" => return out,
                sent => out.push(sent),
            }
        }
    }

    /// The events queued since the last call, per channel.
    fn events(&self) -> HashMap<String, Vec<(Option<String>, Value)>> {
        let events = self.backend.events();
        let mut out: HashMap<String, Vec<_>> = HashMap::new();
        while let Ok(event) = events.try_recv() {
            out.entry(event.channel)
                .or_default()
                .push((event.window, event.payload));
        }
        out
    }

    fn set(&self, patch: Value) {
        self.backend
            .call_raw("SettingsService.Set", json!([{ "patch": patch }]))
            .wait_blocking()
            .unwrap();
    }

    fn open(&self, kind: &Kind, reference: &str, origin: &str, created_at: i64) {
        self.router
            .open(opened(kind, reference, origin, created_at));
    }

    fn target(&self, id: &str) -> String {
        let found = self.router.list().into_iter().find(|p| p.id == id);
        found.map_or_else(|| "?".to_owned(), |p| p.target)
    }

    fn reveal(&self, kind: Kind) {
        let router = self.router.clone();
        testkit::wait(&self.ctx, async move { router.reveal(&kind).await }).unwrap();
    }
}

fn opened(kind: &Kind, reference: &str, origin: &str, created_at: i64) -> Opened {
    Opened {
        kind: kind.clone(),
        reference: reference.to_owned(),
        origin: origin.to_owned(),
        title: format!("T {reference}"),
        created_at: Some(created_at),
    }
}

fn shown(sent: &[Sent]) -> Vec<(&str, &str)> {
    sent.iter()
        .filter_map(|sent| match sent {
            Sent::Show(note) => Some((note.id.as_str(), note.title.as_str())),
            Sent::Clear(_) => None,
        })
        .collect()
}

#[derive(Deserialize)]
struct Step {
    op: String,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    r#ref: String,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    at: i64,
    #[serde(default)]
    window: String,
    #[serde(default)]
    order: i64,
    list: Vec<Routed>,
    shown: Vec<Notification>,
    cleared: Vec<String>,
}

/// Lists and notes recorded from the Go router over one script.
#[test]
fn recorded_sequences() {
    let steps: Vec<Step> = serde_json::from_str(include_str!("../testdata/router.json")).unwrap();
    let rig = Rig::new();
    // The Go run raised nothing.
    rig.set(json!({ "dbMcp": { "focusOnApproval": false } }));
    for (n, step) in steps.into_iter().enumerate() {
        match step.op.as_str() {
            "window" => rig.screen.add(&step.window, step.order),
            "drop" => rig.screen.drop_window(&step.window),
            "focus" => step.window.clone_into(&mut lock(&rig.screen.focused)),
            "reroute" => rig.router.reroute(),
            "claim" => {
                let id = format!("{}:{}", step.kind.0, step.r#ref);
                rig.router.claim(&id, &step.window).unwrap();
            }
            "open" => rig.router.open(Opened {
                kind: step.kind,
                reference: step.r#ref,
                origin: step.origin,
                title: step.title,
                created_at: Some(step.at),
            }),
            "close" => rig.router.close(&step.kind, &step.r#ref),
            other => panic!("unknown step {other}"),
        }
        let sent = rig.notes_sent();
        let mut show = Vec::new();
        let mut cleared = Vec::new();
        for sent in sent {
            match sent {
                Sent::Show(note) => show.push(note),
                Sent::Clear(id) => cleared.push(id),
            }
        }
        assert_eq!(rig.router.list(), step.list, "list after step {n}");
        assert_eq!(show, step.shown, "notes after step {n}");
        assert_eq!(cleared, step.cleared, "cleared after step {n}");
    }
}

#[test]
fn target_routing() {
    let rig = Rig::new();
    rig.open(&Kind::SCHEDULE, "q", "", 1);
    assert_eq!(rig.target("schedule:q"), "", "queued without a window");
    rig.screen.add("a", 1);
    rig.screen.add("z", 0);
    rig.router.reroute();
    assert_eq!(
        rig.target("schedule:q"),
        "z",
        "lowest order, not smallest key"
    );
    rig.open(&Kind::APPROVAL, "o", "a", 2);
    assert_eq!(rig.target("approval:o"), "a", "origin alive");
    rig.screen.drop_window("a");
    assert_eq!(rig.target("approval:o"), "z", "origin gone");
    rig.router.claim("schedule:q", "a").unwrap();
    assert_eq!(rig.target("schedule:q"), "z", "claimed window not open");
    rig.screen.add("a", 1);
    assert_eq!(rig.target("schedule:q"), "a", "claim beats main");
    rig.screen.drop_window("z");
    assert_eq!(rig.target("approval:o"), "a", "next in order is main");
    assert_eq!(
        rig.router.claim("nope", "a").unwrap_err().code,
        "E_NOT_FOUND"
    );
    assert_eq!(rig.router.claim("", "a").unwrap_err().code, "E_CONTRACT");
}

#[test]
fn one_note_per_kind() {
    let rig = Rig::new();
    rig.screen.add("a", 0);
    for reference in ["1", "1", "2"] {
        rig.open(&Kind::APPROVAL, reference, "", 1);
    }
    rig.open(&Kind::SCHEDULE, "s", "", 1);
    let sent = rig.notes_sent();
    assert_eq!(
        shown(&sent),
        [
            ("prompt:approval", "T 1"),
            ("prompt:approval", "2 things await your approval"),
            ("prompt:schedule", "T s"),
        ]
    );
    rig.router.close(&Kind::APPROVAL, "1");
    assert_eq!(shown(&rig.notes_sent()), [("prompt:approval", "T 2")]);
    rig.router.close(&Kind::APPROVAL, "2");
    assert_eq!(rig.notes_sent(), [Sent::Clear("prompt:approval".into())]);
}

#[test]
fn notification_suppression() {
    let rig = Rig::new();
    rig.screen.add("a", 0);
    "a".clone_into(&mut lock(&rig.screen.focused));
    rig.open(&Kind::APPROVAL, "1", "", 1);
    rig.router.close(&Kind::APPROVAL, "1");
    assert_eq!(rig.notes_sent(), [], "focused target, nothing to take back");

    lock(&rig.screen.focused).clear();
    rig.set(json!({ "advanced": { "notifyPrompts": false } }));
    rig.open(&Kind::APPROVAL, "2", "", 1);
    rig.router.send_test();
    assert_eq!(rig.notes_sent(), [], "notes turned off");

    rig.set(json!({ "advanced": { "notifyPrompts": true } }));
    "a".clone_into(&mut lock(&rig.screen.focused));
    rig.router.send_test();
    assert_eq!(
        shown(&rig.notes_sent()),
        [("prompt:test", "Kira Space notifications work")],
        "the test note ignores focus"
    );
}

#[test]
fn reveal_kind() {
    let rig = Rig::new();
    rig.open(&Kind::SCHEDULE, "old", "", 1);
    rig.open(&Kind::SCHEDULE, "new", "", 2);
    rig.events();
    rig.reveal(Kind::SCHEDULE);
    assert_eq!(rig.screen.reopens.load(Ordering::SeqCst), 1);
    assert_eq!(rig.screen.focus_of(), ["reopened"]);
    assert_eq!(
        rig.events()["kira:prompts:reveal"],
        [(Some("reopened".to_owned()), json!({ "id": "schedule:old" }))]
    );
    rig.reveal(Kind::APPROVAL);
    assert_eq!(rig.screen.focus_of(), ["reopened"], "no prompt of the kind");
}

#[test]
fn close_while_a_window_reopens() {
    let rig = Rig::new();
    let (release, gate) = mpsc::channel();
    *lock(&rig.screen.gate) = Some(gate);
    rig.open(&Kind::SCHEDULE, "s", "", 1);
    let router = rig.router.clone();
    let (done, finished) = mpsc::channel();
    rig.ctx.spawn("test reveal", async move {
        router.reveal(&Kind::SCHEDULE).await;
        done.send(()).ok();
        Ok(())
    });
    rig.router.close(&Kind::SCHEDULE, "s");
    release.send(()).unwrap();
    finished.recv_timeout(WAIT).unwrap();
    assert_eq!(rig.screen.focus_of(), Vec::<String>::new());
    assert!(!rig.events().contains_key("kira:prompts:reveal"));
}

#[test]
fn approvals_raise_at_most_once_in_two_seconds() {
    let rig = Rig::new();
    rig.screen.add("a", 0);
    rig.open(&Kind::APPROVAL, "1", "", 1);
    rig.open(&Kind::APPROVAL, "2", "", 2);
    rig.open(&Kind::SCHEDULE, "s", "", 3);
    rig.clock.advance(Duration::from_secs(2));
    rig.open(&Kind::APPROVAL, "3", "", 4);
    // Each raise reveals on a task of its own.
    let events = rig.backend.events();
    let mut reveals = 0;
    while reveals < 2 {
        if events.recv_blocking().unwrap().channel == "kira:prompts:reveal" {
            reveals += 1;
        }
    }
    assert_eq!(rig.screen.focus_of(), ["a", "a"]);
}

/// A prompt opened before the start is kept, announced once the lane runs, and raises nothing.
#[test]
fn open_before_start() {
    let rig = Rig::with(
        |router| router.open(opened(&Kind::APPROVAL, "1", "", 1)),
        Duration::ZERO,
    );
    assert_eq!(shown(&rig.notes_sent()), [("prompt:approval", "T 1")]);
    assert_eq!(rig.router.list().len(), 1);
    assert_eq!(rig.screen.reopens.load(Ordering::SeqCst), 0);
}

#[test]
fn a_slow_show_does_not_pass_its_clear() {
    let rig = Rig::with(|_| {}, Duration::from_millis(300));
    rig.open(&Kind::SCHEDULE, "s", "", 1);
    rig.router.close(&Kind::SCHEDULE, "s");
    let sent = rig.notes_sent();
    assert!(matches!(sent[0], Sent::Show(_)), "{sent:?}");
    assert_eq!(sent[1..], [Sent::Clear("prompt:schedule".into())]);
}

/// Opens, closes and reroutes from several threads: the last list and the last note of each kind
/// say what the final state says.
#[test]
fn concurrent_open_close_reroute() {
    let rig = Rig::new();
    rig.screen.add("a", 0);
    rig.set(json!({ "dbMcp": { "focusOnApproval": false } }));
    rig.events();
    let kinds = [Kind::APPROVAL, Kind::SCHEDULE];
    std::thread::scope(|scope| {
        for i in 0..40 {
            let (router, kind) = (&rig.router, &kinds[i % 2]);
            scope.spawn(move || {
                let reference = i.to_string();
                router.open(opened(kind, &reference, "", i as i64));
                router.reroute();
                if i % 3 != 0 {
                    router.close(kind, &reference);
                }
            });
        }
    });
    let list = rig.router.list();
    let last = rig.events()["kira:prompts:changed"]
        .last()
        .unwrap()
        .1
        .clone();
    assert_eq!(serde_json::from_value::<Vec<Routed>>(last).unwrap(), list);

    let mut latest = HashMap::new();
    for sent in rig.notes_sent() {
        match &sent {
            Sent::Show(note) => latest.insert(note.id.clone(), Some(note.title.clone())),
            Sent::Clear(id) => latest.insert(id.clone(), None),
        };
    }
    for kind in kinds {
        let waiting: Vec<_> = list.iter().filter(|p| p.kind == kind).collect();
        let note = latest[&format!("prompt:{}", kind.0)].clone().unwrap();
        assert!(waiting.len() > 1);
        assert!(note.starts_with(&waiting.len().to_string()), "{note}");
    }
}

#[test]
fn pending_keeps_order_and_one_answer_wins() {
    let mut pending = Pending::default();
    for id in ["b", "a", "c"] {
        assert_eq!(pending.add(id, id), None);
    }
    assert_eq!(pending.add("a", "again"), Some("a"), "same place");
    assert_eq!(pending.snapshot(), ["b", "again", "c"]);
    assert_eq!(pending.remove("again"), None, "by id, not item");
    assert_eq!(pending.remove("a"), Some("again"));
    assert_eq!(pending.remove("a"), None);
    assert_eq!(pending.clear(), ["b", "c"]);
    assert!(pending.is_empty());
}
