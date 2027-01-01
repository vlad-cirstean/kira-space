//! A live daemon and a plain-list model driven by the same operations, decoded from bytes. After
//! each operation the desktop's view must equal the model.
//!
//! A pipe session runs `cat`: each input line comes back as one line record, so the model holds the
//! exact ordered list of lines and hooks. A PTY session runs `cat` with echo off: output arrives in
//! arbitrary chunks, so the model holds its tokens, expected in order, exactly once when the view
//! has no retention gap, and ending with the newest.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/daemon.rs"]
mod daemon;
#[cfg(test)]
#[path = "common/link.rs"]
mod link;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use kira_base::clock::deadline;
    use kira_runner_client::{Error, SeqStore, Session, State};
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{MODE_PTY, SessionInfo, SpawnSpec};
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, unix, wait_for};
    use kira_runner_testkit::hooks::{Hooks, body};
    use kira_runner_testkit::ledger::{Entry, Ledger};
    use kira_runner_testkit::link::{FaultyTransport, Plan};
    use kira_runner_testkit::scenario::{info, peer_options, subsequence_miss};
    use proptest::collection::vec;
    use proptest::num::u8::ANY;
    use proptest::test_runner::{Config, TestRunner};
    use tokio::time::sleep;

    use super::common::case;
    use super::running::{Running, run};
    use super::{daemon, link};

    const MAX_OPS: usize = 48;
    const MAX_SESSIONS: usize = 4;
    const WAIT: Duration = Duration::from_secs(15);
    const POLL: Duration = Duration::from_millis(2);

    struct View {
        id: String,
        pty: bool,
        /// Pipe: `L:<line>` and `H:<hook body>` in journal order. PTY: tokens.
        want: Vec<String>,
        next: usize,
        exited: bool,
        /// The primary view, kept across detaches and client restarts.
        ledger: Arc<Ledger>,
        open: Option<Session>,
    }

    /// Opens `id`, again while the client still holds the session it just saw end.
    async fn reopen(c: &Running, id: &str, ledger: Arc<Ledger>) -> Session {
        loop {
            match c.open(id, ledger.clone()).await {
                Ok(session) => return session,
                Err(Error::AlreadyOpen(_)) => sleep(Duration::from_millis(1)).await,
                Err(error) => panic!("open {id}: {error}"),
            }
        }
    }

    fn superseded(session: &Session) -> bool {
        session.is_done() && matches!(session.error(), Some(Error::Superseded))
    }

    /// Reopens a view that a stale attach of a closed client, still in flight, superseded. The seq
    /// store resumes it where it stopped.
    async fn revive(c: &Running, id: &str, ledger: &Arc<Ledger>, open: &mut Option<Session>) {
        if open.as_ref().is_some_and(superseded) {
            *open = Some(reopen(c, id, ledger.clone()).await);
        }
    }

    /// The `Ts<d>k<n>` tokens in `output`.
    fn tokens(output: &[u8]) -> Vec<String> {
        let mut found = Vec::new();
        let mut i = 0;
        while i < output.len() {
            let rest = &output[i..];
            if rest.len() > 4
                && rest.starts_with(b"Ts")
                && rest[2].is_ascii_digit()
                && rest[3] == b'k'
            {
                let digits = rest[4..].iter().take_while(|b| b.is_ascii_digit()).count();
                if digits > 0 {
                    found.push(String::from_utf8_lossy(&rest[..4 + digits]).into_owned());
                    i += 4 + digits;
                    continue;
                }
            }
            i += 1;
        }
        found
    }

    /// What a ledger holds, in the model's terms.
    fn items(ledger: &Ledger, pty: bool) -> Vec<String> {
        if pty {
            return tokens(&ledger.output());
        }
        ledger
            .entries()
            .iter()
            .filter_map(|entry| {
                let tag = match entry.kind {
                    Kind::Line => "L",
                    Kind::Hook => "H",
                    _ => return None,
                };
                Some(format!("{tag}:{}", String::from_utf8_lossy(&entry.text)))
            })
            .collect()
    }

    /// Why a ledger differs from the model.
    fn differs(view: &View, ledger: &Ledger) -> Option<String> {
        let got = items(ledger, view.pty);
        if !view.pty || ledger.gaps().is_empty() {
            return (got != view.want).then(|| format!("view {got:?}, model {:?}", view.want));
        }
        let newest = got.is_empty() || view.want.is_empty() || got.last() == view.want.last();
        (subsequence_miss(&got, &view.want).is_some() || !newest).then(|| {
            format!(
                "gapped view {got:?} is no in-order, newest-ending part of {:?}",
                view.want
            )
        })
    }

    /// Waits until `ledger`, fed by `open`, equals the model.
    async fn converge(c: &Running, view: &View, ledger: &Arc<Ledger>, open: &mut Option<Session>) {
        let ends_at = deadline(WAIT);
        loop {
            revive(c, &view.id, ledger, open).await;
            let Some(why) = differs(view, ledger) else {
                break;
            };
            assert!(
                deadline(Duration::ZERO) < ends_at,
                "session {} did not converge: {why}",
                view.id
            );
            sleep(POLL).await;
        }
        ledger
            .check(false)
            .unwrap_or_else(|why| panic!("session {}: {why}", view.id));
    }

    struct Run<'a> {
        state: &'a Path,
        daemon: Option<daemon::Daemon>,
        link: Option<link::Link>,
        hooks: Option<Hooks>,
        ft: FaultyTransport,
        client: Option<Running>,
        store: Arc<MemStore>,
        views: Vec<View>,
    }

    impl<'a> Run<'a> {
        async fn new(state: &'a Path) -> Self {
            let mut run = Self {
                state,
                daemon: None,
                link: None,
                hooks: None,
                ft: FaultyTransport::new(unix(state), 0, |_| Plan::default()),
                client: None,
                store: Arc::new(MemStore::default()),
                views: Vec::new(),
            };
            run.start_daemon().await;
            run.start_client().await;
            run
        }

        fn client(&self) -> &Running {
            self.client.as_ref().expect("client")
        }

        async fn start_daemon(&mut self) {
            let mut options = peer_options();
            options.segment = 1024;
            options.retain = 2048;
            options.drain_grace_ms = 200;
            self.daemon = Some(daemon::start(self.state, options).await);
            let link = link::open(self.state).await;
            self.hooks = Some(hooks((*link).clone()).await.unwrap());
            self.link = Some(link);
        }

        async fn stop_daemon(&mut self) {
            self.hooks = None;
            if let Some(link) = self.link.take() {
                link.close().await;
            }
            if let Some(daemon) = self.daemon.take() {
                daemon.close().await;
            }
        }

        async fn start_client(&mut self) {
            let c = run(client(
                Arc::new(self.ft.clone()),
                self.store.clone(),
                |_| {},
            ));
            // Input never queues while the link is down.
            c.wait().await.unwrap();
            for view in &mut self.views {
                if view.open.is_some() {
                    view.open = Some(reopen(&c, &view.id, view.ledger.clone()).await);
                }
            }
            self.client = Some(c);
        }

        async fn stop_client(&mut self) {
            if let Some(c) = self.client.take() {
                c.close().await;
            }
        }

        async fn info(&self, i: usize) -> SessionInfo {
            let link = self.link.as_ref().expect("link");
            info(link, &self.views[i].id).await.unwrap()
        }

        fn pick(&self, arg: u8, live: bool) -> Option<usize> {
            let pool: Vec<usize> = (0..self.views.len())
                .filter(|&i| !live || !self.views[i].exited)
                .collect();
            (!pool.is_empty()).then(|| pool[usize::from(arg) % pool.len()])
        }

        async fn attach(&mut self, i: usize) {
            let view = &self.views[i];
            let session = reopen(self.client(), &view.id, view.ledger.clone()).await;
            self.views[i].open = Some(session);
        }

        fn detach(&mut self, i: usize) {
            if let Some(session) = self.views[i].open.take() {
                session.close();
            }
        }

        async fn spawn(&mut self, arg: u8) {
            if self.views.len() >= MAX_SESSIONS {
                return;
            }
            let id = format!("s{}", self.views.len());
            let pty = arg & 1 == 1;
            let spec = if pty {
                SpawnSpec {
                    mode: MODE_PTY.to_owned(),
                    cols: 80,
                    rows: 24,
                    ..pipe_spec(&id, "stty -echo; echo READY; exec cat")
                }
            } else {
                SpawnSpec {
                    argv: vec!["cat".to_owned()],
                    ..pipe_spec(&id, "")
                }
            };
            self.client().start(spec).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            self.views.push(View {
                id,
                pty,
                want: Vec::new(),
                next: 0,
                exited: false,
                ledger: ledger.clone(),
                open: None,
            });
            self.attach(self.views.len() - 1).await;
            if pty {
                wait_for(WAIT, "READY", || ledger.saw("READY"))
                    .await
                    .unwrap();
            }
        }

        /// A short-lived client's session, for input to a detached view.
        async fn borrowed(&self, id: &str) -> (Running, Session) {
            let c = run(client(
                Arc::new(unix(self.state)),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            c.wait().await.unwrap();
            let session = c.open(id, Arc::new(Ledger::default())).await.unwrap();
            (c, session)
        }

        /// Writes `n` tokens. Pipe lines are awaited in the daemon's journal; a PTY needs its view
        /// open, since only the view shows when its chunks arrived.
        async fn output(&mut self, i: Option<usize>, n: usize, pad: bool) {
            let Some(i) = i else { return };
            if self.views[i].exited || (self.views[i].pty && self.views[i].open.is_none()) {
                return;
            }
            let before = self.info(i).await.last_seq;
            let view = &mut self.views[i];
            let mut input = String::new();
            for _ in 0..n {
                let token = format!("T{}k{}", view.id, view.next);
                view.next += 1;
                let line = match pad {
                    true => format!("{token}{}", "-".repeat(90)),
                    false => token.clone(),
                };
                input.push_str(&line);
                input.push('\n');
                view.want.push(match view.pty {
                    true => token,
                    false => format!("L:{line}"),
                });
            }
            match &self.views[i].open {
                Some(session) => session.input(input.into_bytes()).await.unwrap(),
                None => {
                    let (c, session) = self.borrowed(&self.views[i].id).await;
                    session.input(input.into_bytes()).await.unwrap();
                    self.journaled(i, before + n as u64).await;
                    session.close();
                    c.close().await;
                }
            }
            if !self.views[i].pty {
                self.journaled(i, before + n as u64).await;
            }
        }

        async fn journaled(&self, i: usize, seq: u64) {
            let ends_at = deadline(WAIT);
            while self.info(i).await.last_seq < seq {
                assert!(
                    deadline(Duration::ZERO) < ends_at,
                    "lines never reached the journal"
                );
                sleep(POLL).await;
            }
        }

        async fn hook(&mut self, i: Option<usize>) {
            let Some(i) = i else { return };
            let view = &mut self.views[i];
            if view.exited || view.pty {
                return;
            }
            let sent = body(&view.id, view.want.len());
            let posts = self.hooks.as_ref().expect("hooks");
            posts.post(&view.id, &sent).await.unwrap();
            view.want.push(format!("H:{sent}"));
        }

        async fn finish(&mut self, i: Option<usize>) {
            let Some(i) = i else { return };
            let view = &mut self.views[i];
            if view.exited || (view.pty && view.open.is_none()) {
                return;
            }
            let c = self.client.as_ref().expect("client");
            if let Some(session) = &view.open {
                match view.pty {
                    true => session.input(vec![0x04]).await.unwrap(),
                    false => session.close_input().await.unwrap(),
                }
                let ends_at = deadline(WAIT);
                while view.ledger.exits().len() != 1 {
                    revive(c, &view.id, &view.ledger, &mut view.open).await;
                    assert!(
                        deadline(Duration::ZERO) < ends_at,
                        "no exit applied to {}",
                        view.id
                    );
                    sleep(POLL).await;
                }
            } else {
                let (c, session) = self.borrowed(&self.views[i].id).await;
                session.close_input().await.unwrap();
                let ends_at = deadline(WAIT);
                while self.info(i).await.running {
                    assert!(deadline(Duration::ZERO) < ends_at, "no exit");
                    sleep(POLL).await;
                }
                session.close();
                c.close().await;
            }
            self.views[i].exited = true;
        }

        /// Opens a fresh desktop from seq `from` and checks it against the model (the whole
        /// journal) or against a second full view's records past `from`.
        async fn replay(&mut self, i: usize, from: u64) {
            // A second attach would supersede the primary view.
            let reattach = self.views[i].open.is_some();
            self.detach(i);
            self.check_replay(i, from).await;
            if reattach {
                self.attach(i).await;
            }
        }

        async fn check_replay(&self, i: usize, from: u64) {
            let view = &self.views[i];
            let store = Arc::new(MemStore::default());
            store.set_last_seq(&view.id, from).await.unwrap();
            let c = run(client(Arc::new(unix(self.state)), store, |_| {}));
            let ledger = Arc::new(Ledger::default());
            let mut open = Some(reopen(&c, &view.id, ledger.clone()).await);
            let ends_at = deadline(WAIT);
            loop {
                revive(&c, &view.id, &ledger, &mut open).await;
                let last = self.info(i).await.last_seq;
                let caught = ledger.entries().last().is_some_and(|e| e.seq >= last);
                let done = open.as_ref().is_some_and(Session::is_done);
                if caught || done || last <= from {
                    break;
                }
                assert!(deadline(Duration::ZERO) < ends_at, "replay never caught up");
                sleep(POLL).await;
            }
            if from == 0 {
                converge(&c, view, &ledger, &mut open).await;
                c.close().await;
                return;
            }
            if view.pty {
                c.close().await;
                return;
            }
            // Closed first: a replay attach still in flight would supersede the truth view.
            c.close().await;
            let got = ledger.entries();

            let truth = Arc::new(Ledger::default());
            let c = run(client(
                Arc::new(unix(self.state)),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            let mut open = Some(reopen(&c, &view.id, truth.clone()).await);
            let ends_at = deadline(WAIT);
            loop {
                revive(&c, &view.id, &truth, &mut open).await;
                let last = self.info(i).await.last_seq;
                if truth.entries().last().is_some_and(|e| e.seq >= last) {
                    break;
                }
                assert!(deadline(Duration::ZERO) < ends_at, "truth never caught up");
                sleep(POLL).await;
            }
            c.close().await;
            let records = |entries: &[Entry]| -> Vec<(u64, Vec<u8>)> {
                entries
                    .iter()
                    .filter(|e| e.seq > from)
                    .map(|e| (e.seq, e.text.clone()))
                    .collect()
            };
            assert_eq!(
                records(&got),
                records(&truth.entries()),
                "replay from {from} of {}",
                view.id
            );
        }

        async fn restart_daemon(&mut self) {
            self.stop_client().await;
            self.stop_daemon().await;
            self.start_daemon().await;
            self.start_client().await;
            // A running child does not survive its daemon.
            for view in &mut self.views {
                view.exited = true;
            }
        }

        async fn step(&mut self, op: u8, arg: u8) {
            match op % 11 {
                0 => self.spawn(arg).await,
                1 => {
                    let i = self.pick(arg, true);
                    self.output(i, 1 + usize::from(arg) % 4, false).await;
                }
                2 => {
                    let i = self.pick(arg, true);
                    self.hook(i).await;
                }
                3 => {
                    if let Some(i) = self.pick(arg, false) {
                        self.detach(i);
                    }
                }
                4 => {
                    if let Some(i) = self.pick(arg, false)
                        && self.views[i].open.is_none()
                    {
                        self.attach(i).await;
                    }
                }
                5 => {
                    if let Some(i) = self.pick(arg, false) {
                        let last = self.info(i).await.last_seq;
                        let from = match arg > 0 && last > 0 {
                            true => u64::from(arg) % (last + 1),
                            false => 0,
                        };
                        self.replay(i, from).await;
                    }
                }
                6 => {
                    let before = self.ft.dials();
                    self.ft.cut_last();
                    let c = self.client();
                    wait_for(WAIT, "redial", || {
                        self.ft.dials() > before && c.state().0 == State::Connected
                    })
                    .await
                    .unwrap();
                }
                7 => {
                    self.stop_client().await;
                    self.start_client().await;
                }
                8 => self.restart_daemon().await,
                9 => {
                    let i = self.pick(arg, true);
                    self.output(i, 12, true).await;
                }
                _ => {
                    let i = self.pick(arg, true);
                    self.finish(i).await;
                }
            }
        }
    }

    /// Applies the `op, arg` byte pairs of `data` and checks the views after each one.
    async fn run_model(data: &[u8]) {
        let dir = tempfile::tempdir().expect("dir");
        let mut model = Run::new(dir.path()).await;
        for pair in data.as_chunks::<2>().0.iter().take(MAX_OPS) {
            model.step(pair[0], pair[1]).await;
            let c = model.client.as_ref().expect("client");
            for view in &mut model.views {
                let mut open = view.open.take();
                if open.is_some() {
                    converge(c, view, &view.ledger, &mut open).await;
                }
                view.open = open;
            }
        }
        // Every session again from seq 1.
        for i in 0..model.views.len() {
            model.replay(i, 0).await;
        }
        model.stop_client().await;
        model.stop_daemon().await;
    }

    /// The bytes of a corpus file: `go test fuzz v1`, then `[]byte("...")` with Go escapes.
    fn corpus(text: &str) -> Vec<u8> {
        let quoted = text
            .lines()
            .nth(1)
            .and_then(|line| line.strip_prefix("[]byte(\"")?.strip_suffix("\")"))
            .expect("a []byte line");
        let mut out = Vec::new();
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            out.push(match chars.next().expect("an escape") {
                'x' => {
                    let hex: String = chars.by_ref().take(2).collect();
                    u8::from_str_radix(&hex, 16).expect("hex")
                }
                'a' => 7,
                'b' => 8,
                't' => 9,
                'n' => 10,
                'v' => 11,
                'f' => 12,
                'r' => 13,
                quote @ ('\\' | '"') => quote as u8,
                other => panic!("escape {other}"),
            });
        }
        out
    }

    /// The checked-in inputs cover each operation and the interleavings that matter.
    #[test]
    fn session_model_corpus() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fuzz/FuzzSessionModel");
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .expect("corpus")
            .map(|entry| entry.expect("entry").path())
            .collect();
        files.sort();
        assert!(!files.is_empty(), "an empty corpus");
        for file in files {
            println!("corpus {}", file.display());
            let data = corpus(&std::fs::read_to_string(&file).expect("read"));
            case(async { run_model(&data).await });
        }
    }

    /// Random inputs, shrunk on failure. `PROPTEST_CASES` runs more.
    #[test]
    fn session_model() {
        let mut config = Config {
            failure_persistence: None,
            max_shrink_iters: 64,
            ..Config::default()
        };
        if std::env::var_os("PROPTEST_CASES").is_none() {
            config.cases = 8;
        }
        TestRunner::new(config)
            .run(&vec(ANY, 0..=2 * MAX_OPS), |data| {
                case(async { run_model(&data).await });
                Ok(())
            })
            .unwrap();
    }
}
