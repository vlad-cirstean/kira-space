//! The line session most fault tests drive, and what its delivery must look like.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_base::clock::deadline;
use kira_runner_client::{Client, Conn, Session};
use kira_runner_journal::Kind;
use kira_runner_proto::message::SessionInfo;
use tokio::time::{sleep, timeout};

use crate::client::pipe_spec;
use crate::hooks::{Hooks, body};
use crate::ledger::Ledger;
use crate::program::PeerOptions;

pub const LINES: usize = 30;
/// Bounds a wait on a whole session.
pub const LIMIT: Duration = Duration::from_secs(60);
const HOOK_GAP: Duration = Duration::from_millis(4);

/// A daemon's options as the fault tests start it: a short drain grace.
pub fn peer_options() -> PeerOptions {
    PeerOptions {
        drain_grace_ms: 300,
        ..PeerOptions::default()
    }
}

/// Prints `line0..line<count-1>`, a few ms apart, then exits 0.
pub fn line_script(count: usize) -> String {
    format!("i=0; while [ $i -lt {count} ]; do echo line$i; i=$((i+1)); sleep 0.002; done")
}

pub fn want_lines(count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|i| format!("line{i}").into_bytes())
        .collect()
}

/// A file a script waits for before it ends. A session that must outlive its hook posts needs one:
/// a hook posted after the child ended is refused.
pub struct Hold(PathBuf);

impl Hold {
    /// `dir` must be the test's own.
    pub fn new(dir: &Path, name: &str) -> Self {
        Self(dir.join(format!("release-{name}")))
    }

    /// `script`, then the wait for [`Hold::release`].
    pub fn after(&self, script: &str) -> String {
        let path = self.0.display();
        format!("{script}; while [ ! -e '{path}' ]; do sleep 0.01; done")
    }

    pub fn release(&self) -> io::Result<()> {
        std::fs::write(&self.0, "")
    }
}

/// Posts `count` hooks a few ms apart. Strict ends at the first refusal; else it goes on, since an
/// injected disk fault may refuse a hook that was never acknowledged.
pub async fn post_hooks(
    hooks: &Hooks,
    session: &str,
    count: usize,
    strict: bool,
) -> io::Result<()> {
    for i in 0..count {
        let posted = hooks.post(session, &body(session, i)).await;
        if strict {
            posted?;
        }
        sleep(HOOK_GAP).await;
    }
    Ok(())
}

/// Waits until the session ended.
pub async fn finished(session: &Session, limit: Duration) -> io::Result<()> {
    timeout(limit, session.done()).await.map_err(|_| {
        let why = format!("{} never ended, last seq {}", session.id(), session.last());
        io::Error::new(io::ErrorKind::TimedOut, why)
    })
}

/// What the runner says of a session.
pub async fn info(conn: &Conn, session: &str) -> io::Result<SessionInfo> {
    conn.list()
        .await
        .map_err(io::Error::other)?
        .into_iter()
        .find(|info| info.session == session)
        .ok_or_else(|| io::Error::other(format!("the runner has no session {session}")))
}

/// Polls the runner until `ok` holds of a session.
pub async fn wait_info(
    conn: &Conn,
    session: &str,
    what: &str,
    ok: impl Fn(&SessionInfo) -> bool,
) -> io::Result<SessionInfo> {
    let ends_at = deadline(LIMIT);
    loop {
        let info = info(conn, session).await?;
        if ok(&info) {
            return Ok(info);
        }
        if deadline(Duration::ZERO) >= ends_at {
            let why = format!("timed out waiting for {what} of {session}");
            return Err(io::Error::new(io::ErrorKind::TimedOut, why));
        }
        sleep(Duration::from_millis(5)).await;
    }
}

/// A started line session.
pub struct Started {
    id: String,
    hold: Option<Hold>,
}

/// Starts the line session `id`, held open when hooks are to follow.
pub async fn start(client: &Client, dir: &Path, id: &str, hooks: usize) -> io::Result<Started> {
    let hold = (hooks > 0).then(|| Hold::new(dir, id));
    let script = line_script(LINES);
    let script = match &hold {
        Some(hold) => hold.after(&script),
        None => script,
    };
    client
        .start(pipe_spec(id, &script))
        .await
        .map_err(io::Error::other)?;
    Ok(Started {
        id: id.to_owned(),
        hold,
    })
}

/// A line session that ran to its end.
pub struct Driven {
    pub ledger: Arc<Ledger>,
    pub session: Session,
}

impl Started {
    /// Lets a held session end, for a case that attaches on its own.
    pub fn release(&self) -> io::Result<()> {
        self.hold.as_ref().map_or(Ok(()), Hold::release)
    }

    /// Attaches, posts `count` hooks into the running session and waits for its end.
    pub async fn finish(
        self,
        client: &Client,
        hooks: &Hooks,
        count: usize,
        strict: bool,
    ) -> io::Result<Driven> {
        let ledger = Arc::new(Ledger::default());
        let session = client
            .open(&self.id, ledger.clone())
            .await
            .map_err(io::Error::other)?;
        let posted = post_hooks(hooks, &self.id, count, strict).await;
        self.release()?;
        finished(&session, LIMIT).await?;
        posted?;
        Ok(Driven { ledger, session })
    }
}

/// [`start`] and [`Started::finish`] with every hook required.
pub async fn drive(
    client: &Client,
    hooks: &Hooks,
    dir: &Path,
    id: &str,
    count: usize,
) -> io::Result<Driven> {
    let started = start(client, dir, id, count).await?;
    started.finish(client, hooks, count, true).await
}

impl Driven {
    /// The delivery contract of a line session: every seq once and dense, every line in order,
    /// every acknowledged hook once and in order, one clean exit.
    pub fn verify(&self, hooks: &Hooks, lines: usize) -> Result<(), String> {
        if let Some(error) = self.session.error() {
            return Err(format!("session error: {error}"));
        }
        self.ledger.check(true)?;
        let got = self.ledger.texts(Kind::Line);
        if got != want_lines(lines) {
            let got: Vec<_> = got
                .iter()
                .map(|line| String::from_utf8_lossy(line))
                .collect();
            return Err(format!("lines {got:?}, want {lines}"));
        }
        self.ledger
            .hooks_delivered(&hooks.acked(self.session.id()))?;
        match self.ledger.exits().as_slice() {
            [exit] if exit.code == 0 && !exit.lost => Ok(()),
            exits => Err(format!("exit records {exits:?}, want one clean exit")),
        }
    }
}

/// The index of the first element of `want` not found, in order, in `got`.
pub fn subsequence_miss<T: PartialEq>(want: &[T], got: &[T]) -> Option<usize> {
    let mut left = got.iter();
    want.iter().position(|want| !left.any(|got| got == want))
}
