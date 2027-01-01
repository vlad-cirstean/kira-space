use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use kira_base::clock::SystemClock;
use kira_base::sync::lock;
use kira_config::{Projection, ProjectionError};
use kira_files::Service;

use super::{ContextError, ContextStore, MAX_BYTES, Options};

#[derive(Default)]
struct Kept(Mutex<HashMap<String, String>>);

impl Projection for Kept {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        Ok(lock(&self.0).clone())
    }

    fn record(&self, file: &str, value: &str, _: i64) -> Result<(), ProjectionError> {
        lock(&self.0).insert(file.to_owned(), value.to_owned());
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        lock(&self.0).remove(file);
        Ok(())
    }
}

/// A launch reads the last good text, and only copies nobody used for 30 days go away.
#[test]
fn a_snapshot_follows_the_last_good_text_and_old_ones_go() {
    let home = tempfile::tempdir().expect("temp dir");
    let snapshots = home.path().join("agent-context");
    let open = || {
        ContextStore::new(Options {
            dir: home.path().join("agent"),
            snapshot_dir: snapshots.clone(),
            projection: Box::new(Kept::default()),
            app: "Space".to_owned(),
            keeps_on_resume: Arc::new(Vec::new),
            clock: Arc::new(SystemClock),
        })
        .expect("store")
    };
    let store = open();
    assert_eq!(store.snapshot(), Ok(None));
    let first = store.save("first\n", "").expect("saved");
    assert_eq!(store.save("lost", ""), Err(ContextError::Conflict));
    let old = store.snapshot().expect("written").expect("a path");
    assert_eq!(std::fs::read_to_string(&old).expect("read"), "first\n");

    let second = store.save("second", &first.hash).expect("saved");
    let current = store.snapshot().expect("written").expect("a path");
    assert!(old.exists(), "a recent copy stays");

    let large = "x".repeat(MAX_BYTES + 1);
    let broken = store.save(&large, &second.hash).expect("saved");
    assert!(broken.problem.is_some() && broken.last_good);
    assert_eq!(store.snapshot(), Ok(Some(current.clone())));

    let long_ago = SystemTime::now() - Duration::from_secs(31 * 24 * 60 * 60);
    for path in [&old, &current] {
        Service::host_private()
            .set_times(path, long_ago)
            .expect("aged");
    }
    // The next launch prunes: the copy it uses is touched first and stays.
    let store = open();
    store.save("second", &broken.hash).expect("saved");
    assert_eq!(store.snapshot(), Ok(Some(current.clone())));
    assert!(current.exists() && !old.exists());
}
