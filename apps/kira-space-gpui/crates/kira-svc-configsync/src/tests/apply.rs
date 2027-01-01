//! An apply that fails or is cut at any step, and what a secret may reach.

use std::collections::BTreeMap;
use std::fmt::{Debug, Write as _};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};

use super::recorded::{NOW, NoChecks, Repos, home, repo_set, shared, tree_of};
use crate::apply::{self, HostWrite};
use crate::journal;
use crate::plan::{Env, build_plan};
use crate::rows::{Choices, Plan, preview};
use crate::settings;
use crate::tree::SharedTree;

const RECORDED_COMMIT: &str = "first";

fn env(dir: &Path) -> Env<'_> {
    Env {
        home: dir,
        checks: &NoChecks,
        repos: Some(&Repos),
    }
}

fn now() -> Timestamp {
    NOW.parse().unwrap()
}

fn plan_of(dir: &Path, tree: &SharedTree) -> Plan {
    let settings = settings::load(dir).unwrap();
    build_plan(&env(dir), tree, &settings, &repo_set()).unwrap()
}

fn put(tree: &mut SharedTree, module: &str, file: &str, text: &str) {
    tree.files
        .entry(module.to_owned())
        .or_default()
        .insert(file.to_owned(), text.as_bytes().to_vec());
}

/// A home after a first pull, and a shared tree that modifies and deletes.
fn pulled() -> (tempfile::TempDir, SharedTree) {
    let dir = home("journal_applying_before");
    let mut tree = shared(RECORDED_COMMIT);
    let plan = plan_of(dir.path(), &tree);
    apply::apply(&env(dir.path()), &HostWrite, &plan, &Choices::new(), now()).unwrap();
    fs::remove_dir_all(dir.path().join("backups")).unwrap();
    "next".clone_into(&mut tree.commit);
    put(&mut tree, "connections", "db.yaml", "name: db\nhost: two\n");
    put(&mut tree, "agent", "context.md", "# Second\n");
    put(&mut tree, "agent", "settings.yaml", "model: sonnet\n");
    put(
        &mut tree,
        "repos",
        "app.yaml",
        "origin: https://example.com/acme/app.git\nintegration_branches: [next]\n",
    );
    tree.files.get_mut("api").unwrap().clear();
    (dir, tree)
}

/// The home without what a failed apply may leave: its backup.
fn state_of(dir: &Path) -> BTreeMap<String, String> {
    tree_of(dir)
        .into_iter()
        .filter(|(path, _)| !path.starts_with("backups"))
        .collect()
}

#[derive(Clone, Copy)]
enum Stop {
    Fail,
    Cut,
    /// The write goes through, then the committed journal cannot be written.
    BlockJournal,
}

/// Stops at write number `at`, counted from zero.
struct Faulty<'a> {
    home: &'a Path,
    at: usize,
    stop: Stop,
    writes: AtomicUsize,
}

impl<'a> Faulty<'a> {
    fn new(home: &'a Path, at: usize, stop: Stop) -> Self {
        Self {
            home,
            at,
            stop,
            writes: AtomicUsize::new(0),
        }
    }
}

impl apply::Write for Faulty<'_> {
    fn write(&self, path: &Path, data: &[u8]) -> Result<(), String> {
        if self.writes.fetch_add(1, Ordering::SeqCst) != self.at {
            return HostWrite.write(path, data);
        }
        match self.stop {
            Stop::Fail => Err("disk full".to_owned()),
            Stop::Cut => panic!("cut"),
            Stop::BlockJournal => {
                let journal = journal::path(self.home);
                fs::remove_file(&journal).unwrap();
                fs::create_dir_all(journal.join("in-the-way")).unwrap();
                HostWrite.write(path, data)
            }
        }
    }
}

/// How many config writes the second pull makes.
fn writes() -> usize {
    let (dir, tree) = pulled();
    let count = Faulty::new(dir.path(), usize::MAX, Stop::Fail);
    let plan = plan_of(dir.path(), &tree);
    apply::apply(&env(dir.path()), &count, &plan, &Choices::new(), now()).unwrap();
    count.writes.into_inner()
}

#[test]
fn a_failed_write_or_a_cut_at_any_write_leaves_the_home_as_it_was() {
    let writes = writes();
    assert!(writes >= 4, "{writes}");
    for at in 0..writes {
        for stop in [Stop::Fail, Stop::Cut] {
            let (dir, tree) = pulled();
            let plan = plan_of(dir.path(), &tree);
            let before = state_of(dir.path());
            let faulty = Faulty::new(dir.path(), at, stop);
            let ran = catch_unwind(AssertUnwindSafe(|| {
                apply::apply(&env(dir.path()), &faulty, &plan, &Choices::new(), now())
            }));
            if matches!(stop, Stop::Cut) {
                assert!(ran.is_err() && apply::interrupted(dir.path()));
                apply::recover(dir.path()).unwrap();
            } else {
                assert!(ran.is_ok_and(|r| r.is_err()));
            }
            assert_eq!(state_of(dir.path()), before, "write {at}");
            assert!(!apply::interrupted(dir.path()));
        }
    }
}

#[test]
fn a_folder_that_refuses_stops_the_apply_with_nothing_changed() {
    // The backup, the journal, the staged base and the committed journal, in turn.
    for blocked in 0..4 {
        let (dir, tree) = pulled();
        let plan = plan_of(dir.path(), &tree);
        let sync = settings::sync_dir(dir.path());
        match blocked {
            0 => fs::write(dir.path().join("backups"), "").unwrap(),
            1 => fs::create_dir_all(journal::path(dir.path()).join("in-the-way")).unwrap(),
            2 => {
                fs::remove_dir_all(sync.join("base/connections")).unwrap();
                fs::write(sync.join("base/connections"), "").unwrap();
            }
            _ => {}
        }
        let mut before = state_of(dir.path());
        let last = writes() - 1;
        let write = Faulty::new(
            dir.path(),
            if blocked == 3 { last } else { usize::MAX },
            Stop::BlockJournal,
        );
        let failed = apply::apply(&env(dir.path()), &write, &plan, &Choices::new(), now());
        assert!(failed.is_err(), "step {blocked}");
        let mut after = state_of(dir.path());
        if blocked == 3 {
            before.retain(|path, _| !path.contains("apply.json"));
            after.retain(|path, _| !path.contains("apply.json"));
        }
        assert_eq!(after, before, "step {blocked}");
    }
}

#[test]
fn recover_ends_an_apply_stopped_after_the_commit() {
    let (done, tree) = pulled();
    let plan = plan_of(done.path(), &tree);
    apply::apply(&env(done.path()), &HostWrite, &plan, &Choices::new(), now()).unwrap();

    let (dir, tree) = pulled();
    let plan = plan_of(dir.path(), &tree);
    let state = settings::sync_dir(dir.path()).join("state.json");
    let saved = fs::read(&state).ok();
    fs::remove_file(&state).ok();
    fs::create_dir_all(state.join("in-the-way")).unwrap();
    let stopped = apply::apply(&env(dir.path()), &HostWrite, &plan, &Choices::new(), now());
    assert!(stopped.is_err() && apply::interrupted(dir.path()));
    fs::remove_dir_all(&state).unwrap();
    if let Some(saved) = saved {
        fs::write(&state, saved).unwrap();
    }
    apply::recover(dir.path()).unwrap();
    apply::recover(dir.path()).unwrap();
    assert_eq!(state_of(dir.path()), state_of(done.path()));
}

#[test]
fn a_journal_that_points_elsewhere_is_refused_untouched() {
    let dir = home("journal_applying_cut");
    let path = journal::path(dir.path());
    let original = fs::read_to_string(&path).unwrap();
    for (from, to) in [
        ("\"agent\"", "\"elsewhere\""),
        ("\"settings.yaml\"", "\"../settings.yaml\""),
        ("/backups/configsync-", "/other/configsync-"),
    ] {
        assert!(original.contains(from), "{from}");
        fs::write(&path, original.replacen(from, to, 1)).unwrap();
        let before = tree_of(dir.path());
        assert!(apply::recover(dir.path()).is_err(), "{to}");
        assert_eq!(tree_of(dir.path()), before);
    }
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<String>>);

/// One event's fields as text.
#[derive(Default)]
struct Seen(String);

impl Visit for Seen {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        write!(self.0, " {}={value:?}", field.name()).ok();
    }
}

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut seen = Seen::default();
        event.record(&mut seen);
        self.0.lock().unwrap().push_str(&seen.0);
    }
}

#[test]
fn a_seeded_secret_reaches_no_message_log_or_sync_file() {
    const SEEDED: &str = "hunter2-seeded-5d20";
    let capture = Capture::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(capture.clone()));
    let (dir, mut tree) = pulled();
    for (module, file, text) in [
        ("connections", "db.yaml", format!("password: {SEEDED}\n")),
        ("connections", "broken.yaml", format!("a: \"{SEEDED}\n")),
        (
            "connections",
            "twice.yaml",
            format!("{SEEDED}: 1\n{SEEDED}: 2\n"),
        ),
        (
            "agent",
            "settings.yaml",
            format!("env:\n  API_TOKEN: {SEEDED}\n"),
        ),
        ("prompts", "llm-prompts.json", format!("{{\"{SEEDED}\"")),
        (
            "repos",
            "app.yaml",
            format!(
                "origin: https://example.com/acme/app.git\nworktree:\n  prepare_script: psql postgres://u:{SEEDED}@db/app\n"
            ),
        ),
    ] {
        put(&mut tree, module, file, &text);
    }
    let plan = plan_of(dir.path(), &tree);
    let shown = preview(&env(dir.path()), &plan, "token".to_owned(), 0);
    let shown = serde_json::to_string(&shown).unwrap();
    assert!(shown.contains("blocked"), "{shown}");
    assert!(!shown.contains(SEEDED), "{shown}");

    // A rollback that cannot drop its journal logs, and says nothing of the files.
    let failed = apply::apply(
        &env(dir.path()),
        &Faulty::new(dir.path(), 0, Stop::BlockJournal),
        &plan,
        &Choices::new(),
        now(),
    );
    let failed = failed.unwrap_err();
    assert!(!format!("{failed:?}").contains(SEEDED), "{failed:?}");
    assert!(!capture.0.lock().unwrap().is_empty());
    assert!(!capture.0.lock().unwrap().contains(SEEDED));
    for (path, content) in tree_of(dir.path()) {
        assert!(!content.contains(SEEDED), "{path}");
    }

    let journal = journal::path(dir.path());
    fs::remove_dir_all(&journal).ok();
    fs::write(&journal, format!("{{\"state\": {SEEDED}")).unwrap();
    let unreadable = apply::recover(dir.path()).unwrap_err();
    assert!(!unreadable.contains(SEEDED), "{unreadable}");
}
