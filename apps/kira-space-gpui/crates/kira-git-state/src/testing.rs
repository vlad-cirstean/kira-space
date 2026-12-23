//! Setup the store and graph tests share.

use std::sync::Arc;

use gpui::{App, Entity};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_query::{client, hub};
use kira_wire::{Empty, bridge};

use crate::client::GitWindow;
use crate::graph::TipRef;
use crate::store::CommitRecord;

/// The app's side of a fake backend, and the window `w1` whose reset it answers.
pub(crate) fn window(fake: &Arc<Fake>, cx: &mut App) -> Entity<GitWindow> {
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    client::install(backend.clone(), cx);
    hub::install(backend.events(), cx);
    GitWindow::of("w1", cx)
}

pub(crate) fn sha(n: u32) -> String {
    format!("{n:040x}")
}

pub(crate) fn commit(n: u32, parents: &[u32]) -> CommitRecord {
    CommitRecord {
        sha: sha(n),
        parents: parents.iter().map(|&p| sha(p)).collect(),
        subject: format!("c{n}"),
        ..CommitRecord::default()
    }
}

pub(crate) fn tip(n: u32, key: &str) -> TipRef {
    TipRef {
        sha: sha(n),
        key: key.into(),
        label: key.into(),
    }
}
