use std::future::{Future, pending};
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_files::{Service, TempDir, WriteOptions};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;

use super::{FolderWatch, QUIET, watch_dir};

fn start(dir: &Path) -> (FolderWatch, UnboundedReceiver<()>, impl Future<Output = ()>) {
    let (fired, changes) = unbounded_channel();
    let (watch, run) = watch_dir(dir, ".yaml", move || fired.send(()).unwrap()).unwrap();
    (watch, changes, run)
}

/// A config folder not yet made.
fn folder() -> (TempDir, PathBuf) {
    let base = Service::host().temp_dir(None, "watch-*").unwrap();
    let dir = base.path().join("workflows");
    (base, dir)
}

/// Drives the watch while `body` runs.
async fn watching(run: impl Future<Output = ()>, body: impl Future<Output = ()>) {
    let run = async {
        run.await;
        // A stopped watch ends; the body still runs to its end.
        pending::<()>().await;
    };
    tokio::select! {
        () = run => {}
        () = body => {}
    }
}

async fn fires(changes: &mut UnboundedReceiver<()>) {
    timeout(Duration::from_secs(5), changes.recv())
        .await
        .expect("no change within 5s")
        .expect("watch ended");
}

async fn stays_quiet(changes: &mut UnboundedReceiver<()>) {
    assert!(
        timeout(QUIET * 3, changes.recv()).await.is_err(),
        "unexpected change"
    );
}

fn write(path: &Path, text: &[u8]) {
    Service::host()
        .write(path, text, &WriteOptions::default())
        .unwrap();
}

#[tokio::test]
async fn one_call_per_burst_for_config_files_only() {
    let (_base, dir) = folder();
    Service::host().mkdir(&dir).unwrap();
    let (watch, mut changes, run) = start(&dir);
    let body = async {
        let file = dir.join("a.yaml");

        for text in [b"0", b"1", b"2", b"3", b"4"] {
            write(&file, text);
        }
        fires(&mut changes).await;
        stays_quiet(&mut changes).await;

        write(&dir.join(".a.yaml.tmp-1"), b"x");
        write(&dir.join("notes.txt"), b"x");
        stays_quiet(&mut changes).await;

        Service::host().remove(&file).unwrap();
        fires(&mut changes).await;
        watch.stop();
    };
    watching(run, body).await;
}

#[tokio::test]
async fn a_folder_created_later_is_watched() {
    let (_base, dir) = folder();
    let (_watch, mut changes, run) = start(&dir);
    let body = async {
        Service::host().mkdir(&dir).unwrap();
        fires(&mut changes).await;
        stays_quiet(&mut changes).await;
        write(&dir.join("b.yaml"), b"x");
        fires(&mut changes).await;
    };
    watching(run, body).await;
}

#[tokio::test]
async fn an_atomic_write_fires_once() {
    let (_base, dir) = folder();
    let (_watch, mut changes, run) = start(&dir);
    let body = async {
        write(&dir.join("flow.yaml"), b"a: 1\n");
        fires(&mut changes).await;
        stays_quiet(&mut changes).await;
    };
    watching(run, body).await;
}
