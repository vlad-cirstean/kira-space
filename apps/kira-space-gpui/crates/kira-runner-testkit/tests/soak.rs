//! Eight mixed PTY and pipe sessions against a daemon process while the link takes seeded faults,
//! the desktop restarts and the daemon is killed now and then. `KIRA_RUNNER_SOAK=10m` sets the
//! length; without it the run is short, so the code stays exercised.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use fastrand::Rng;
    use futures_util::future::join_all;
    use kira_base::clock::deadline;
    use kira_base::sync::lock;
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{DebugInfo, MODE_PTY, SpawnSpec};
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, stats};
    use kira_runner_testkit::hooks::{Hooks, body};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{Fault, FaultyTransport, Plan};
    use kira_runner_testkit::proc::{Proc, dir_size, no_stray_groups, pgids};
    use kira_runner_testkit::program::{Kind as Program, PeerOptions};
    use kira_runner_testkit::scenario::subsequence_miss;
    use kira_runner_testkit::seeds;
    use tokio::sync::RwLock;
    use tokio::time::{sleep, timeout};

    use super::common::case;
    use super::running::{Running, run};

    const SOAK_ENV: &str = "KIRA_RUNNER_SOAK";
    const SLOTS: usize = 8;
    const RETAIN: u64 = 256 << 10;
    const SEGMENT: u64 = 64 << 10;
    /// Every live or unforgotten session holds retention, two segments more and its events.
    const JOURNAL_BOUND: u64 = (SLOTS as u64 * 3) * (RETAIN + 3 * SEGMENT) + (8 << 20);

    struct Finished {
        id: String,
        pty: bool,
        lines: usize,
        ledger: Arc<Ledger>,
        acked: Vec<String>,
    }

    /// The desktop side: one client at a time, replaced on a schedule, with every unfinished
    /// session reattached from the shared seq store.
    struct Fleet {
        transport: FaultyTransport,
        store: Arc<MemStore>,
        /// A restart writes; a slot's calls read, so none meets a closed client.
        client: RwLock<Option<Running>>,
        active: Mutex<HashMap<String, Arc<Ledger>>>,
        hooks: tokio::sync::Mutex<Option<Hooks>>,
    }

    impl Fleet {
        fn fresh(&self) -> Running {
            run(client(
                Arc::new(self.transport.clone()),
                self.store.clone(),
                |config| config.offline_after = 3,
            ))
        }

        /// The desktop quits and starts again; agents keep running in the daemon.
        async fn restart(&self) {
            let mut current = self.client.write().await;
            if let Some(old) = current.take() {
                old.close().await;
            }
            let next = self.fresh();
            let active: Vec<_> = lock(&self.active).clone().into_iter().collect();
            for (id, ledger) in active {
                next.open(&id, ledger).await.unwrap();
            }
            *current = Some(next);
        }

        /// Posts one hook, on a new link when the last one died. Only an acknowledged one counts.
        async fn post(&self, id: &str, sent: &str) -> bool {
            let mut kept = self.hooks.lock().await;
            if let Some(posts) = kept.as_ref()
                && posts.post(id, sent).await.is_ok()
            {
                return true;
            }
            let client = self.client.read().await;
            let c = client.as_ref().expect("client");
            let fresh = async { hooks(c.wait().await.ok()?).await.ok() };
            let Ok(Some(posts)) = timeout(Duration::from_secs(5), fresh).await else {
                return false;
            };
            let posted = posts.post(id, sent).await.is_ok();
            *kept = Some(posts);
            posted
        }

        /// Runs generations of one slot until `ends_at`.
        async fn slot(
            &self,
            slot: usize,
            rng: &Mutex<Rng>,
            ends_at: tokio::time::Instant,
        ) -> Vec<Finished> {
            let mut finished = Vec::new();
            for generation in 0.. {
                if deadline(Duration::ZERO) >= ends_at {
                    break;
                }
                let id = format!("slot{slot}-g{generation}");
                let pty = slot.is_multiple_of(2);
                let lines = lock(rng).usize(100..500);
                // A padded PTY session outruns its retention.
                let fill = match pty {
                    true => " $(printf 'x%.0s' $(seq 1 400))",
                    false => "",
                };
                let script = format!(
                    "i=0; f=\"{fill}\"; while [ $i -lt {lines} ]; do echo \"T$i$f\"; \
                     i=$((i+1)); sleep 0.004; done"
                );
                let mut spec: SpawnSpec = pipe_spec(&id, &script);
                if pty {
                    spec.mode = MODE_PTY.to_owned();
                    spec.cols = 200;
                    spec.rows = 50;
                }
                let ledger = Arc::new(Ledger::default());
                {
                    let client = self.client.read().await;
                    let c = client.as_ref().expect("client");
                    c.start(spec)
                        .await
                        .unwrap_or_else(|e| panic!("start {id}: {e}"));
                    c.open(&id, ledger.clone())
                        .await
                        .unwrap_or_else(|e| panic!("open {id}: {e}"));
                    lock(&self.active).insert(id.clone(), ledger.clone());
                }
                let mut acked = Vec::new();
                let stuck = ends_at + Duration::from_secs(300);
                for i in 0.. {
                    if !ledger.exits().is_empty() {
                        break;
                    }
                    assert!(
                        deadline(Duration::ZERO) < stuck,
                        "{id} never exited: applied {} records",
                        ledger.count()
                    );
                    if i % 5 == 0 {
                        let sent = body(&id, i / 5);
                        if self.post(&id, &sent).await {
                            acked.push(sent);
                        }
                    }
                    sleep(Duration::from_millis(5)).await;
                }
                lock(&self.active).remove(&id);
                // A daemon kill may take the request with it; the journal bound covers what stays.
                if let Some(c) = self.client.read().await.as_ref() {
                    c.forget(&id).await.ok();
                }
                finished.push(Finished {
                    id,
                    pty,
                    lines,
                    ledger,
                    acked,
                });
            }
            finished
        }
    }

    /// The numbers of the `T<n>` tokens of `text`.
    fn numbers(text: &[u8]) -> Vec<usize> {
        text.split(|&b| b == b'T')
            .skip(1)
            .filter_map(|rest| {
                let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()
            })
            .collect()
    }

    /// One finished session against the delivery contract.
    fn verify(session: &Finished) -> Result<(), String> {
        let ledger = &session.ledger;
        ledger.check(true)?;
        let exits = ledger.exits();
        let [exit] = exits.as_slice() else {
            return Err(format!("{} exit records", exits.len()));
        };
        let seen = match session.pty {
            true => numbers(&ledger.output()),
            false => ledger
                .texts(Kind::Line)
                .iter()
                .flat_map(|line| numbers(line))
                .collect(),
        };
        // A retention gap may only cut the front, a lost exit only the end.
        if let Some(pair) = seen.windows(2).find(|pair| pair[1] != pair[0] + 1) {
            return Err(format!("tokens jump from {} to {}", pair[0], pair[1]));
        }
        if !exit.lost && exit.code == 0 && seen.last().is_some_and(|&n| n != session.lines - 1) {
            return Err(format!("clean exit but last token {:?}", seen.last()));
        }
        if seen.first().is_some_and(|&n| n != 0) && ledger.gaps().is_empty() {
            return Err(format!(
                "first token {:?} without a gap record",
                seen.first()
            ));
        }
        let acked: Vec<Vec<u8>> = session
            .acked
            .iter()
            .map(|s| s.clone().into_bytes())
            .collect();
        if let Some(i) = subsequence_miss(&acked, &ledger.texts(Kind::Hook)) {
            return Err(format!("hook {i} was acknowledged and never applied"));
        }
        Ok(())
    }

    /// `90s`, `10m` or `4h`.
    fn duration(text: &str) -> Option<Duration> {
        let (number, unit) = text.split_at_checked(text.len().checked_sub(1)?)?;
        let scale = match unit {
            "s" => 1,
            "m" => 60,
            "h" => 3600,
            _ => return None,
        };
        Some(Duration::from_secs(number.parse::<u64>().ok()? * scale))
    }

    fn links(rng: &mut Rng) -> impl Fn(usize) -> Plan + Send + Sync + 'static {
        let rng = Mutex::new(Rng::with_seed(rng.u64(..)));
        move |_| {
            let mut rng = lock(&rng);
            if rng.bool() {
                return Plan::default();
            }
            let kinds = [
                Fault::Cut,
                Fault::Truncate,
                Fault::HalfClose,
                Fault::Partition,
            ];
            let fault = kinds[rng.usize(0..kinds.len())];
            let mut plan = Plan::random(&mut rng, fault);
            // A handshake and some records pass first, so every link makes progress.
            plan.after = plan.after / 2 + 200;
            plan.hold /= 2;
            plan
        }
    }

    /// The delivery contract on every session, the journal's disk bound, and no leaked goroutine,
    /// descriptor or process.
    #[test]
    fn runner_soak() {
        case(async {
            let length = match std::env::var(SOAK_ENV) {
                Ok(text) if !text.is_empty() => {
                    duration(&text).unwrap_or_else(|| panic!("{SOAK_ENV}={text:?}"))
                }
                _ => Duration::from_secs(4),
            };
            let seed = seeds::seeds(usize::MAX).expect("seeds")[0];
            let _replay = seeds::Replay {
                test: "runner_soak",
                seed,
            };
            let mut rng = seeds::rng(seed);
            let home = tempfile::tempdir().expect("home");
            let daemon = Proc::new(home.path(), Program::SuitePeer).await.unwrap();
            let options = PeerOptions {
                debug: true,
                segment: SEGMENT,
                retain: RETAIN,
                ..PeerOptions::default()
            };
            options.write(&daemon.state).unwrap();
            let transport = FaultyTransport::new(daemon.transport(), rng.u64(..), links(&mut rng));
            let fleet = Fleet {
                transport: transport.clone(),
                store: Arc::new(MemStore::default()),
                client: RwLock::new(None),
                active: Mutex::new(HashMap::new()),
                hooks: tokio::sync::Mutex::new(None),
            };
            let first = fleet.fresh();
            first.wait().await.unwrap();
            *fleet.client.write().await = Some(first);
            let clean = daemon.transport();
            let base = stats(&clean).await.unwrap();

            let ends_at = deadline(length);
            let rng = Mutex::new(rng);
            let slots = join_all((0..SLOTS).map(|slot| fleet.slot(slot, &rng, ends_at)));
            // Desktop restarts, daemon kills and the disk bound, each on its own schedule.
            let schedule = async {
                let restart_in = || {
                    let mut rng = lock(&rng);
                    match length >= Duration::from_secs(300) {
                        true => Duration::from_secs(rng.u64(30..90)),
                        false => {
                            let step = length / 6;
                            step + Duration::from_millis(rng.u64(0..=step.as_millis() as u64))
                        }
                    }
                };
                let kill_every = (length / 3).max(Duration::from_secs(2));
                let mut restart = deadline(restart_in());
                let mut kill = deadline(kill_every);
                let (mut kills, mut restarts) = (0, 0);
                let mut checks = 0_u32;
                while deadline(Duration::ZERO) < ends_at {
                    sleep(Duration::from_millis(20)).await;
                    let now = deadline(Duration::ZERO);
                    if now > restart {
                        fleet.restart().await;
                        restarts += 1;
                        restart = deadline(restart_in());
                    } else if now > kill {
                        // None may run just now; the next dial starts one.
                        if daemon.kill().await.is_ok() {
                            kills += 1;
                        }
                        kill = deadline(kill_every);
                    }
                    checks += 1;
                    if checks.is_multiple_of(50) {
                        let size = dir_size(&daemon.state.join("journal"));
                        assert!(
                            size <= JOURNAL_BOUND,
                            "journal is {size}, bound {JOURNAL_BOUND}"
                        );
                    }
                }
                (kills, restarts)
            };
            let (done, (kills, restarts)) = tokio::join!(slots, schedule);

            let finished: Vec<Finished> = done.into_iter().flatten().collect();
            assert!(!finished.is_empty(), "no session finished");
            let failures: Vec<String> = finished
                .iter()
                .filter_map(|s| {
                    let why = verify(s).err()?;
                    Some(format!(
                        "{} ({} lines, pty={}): {why}",
                        s.id, s.lines, s.pty
                    ))
                })
                .collect();
            assert!(failures.is_empty(), "{failures:#?}");
            let lost = finished
                .iter()
                .filter(|s| s.ledger.exits().iter().any(|exit| exit.lost))
                .count();
            println!(
                "{} sessions, {lost} lost to {kills} daemon kills, {restarts} client restarts, \
                 {} links dialed, {} faults fired",
                finished.len(),
                transport.dials(),
                transport.fired()
            );
            fleet.hooks.lock().await.take();
            if let Some(c) = fleet.client.write().await.take() {
                c.close().await;
            }

            // The daemon is back to its idle resource counts.
            let ends_at = deadline(Duration::from_secs(60));
            let idle = |now: &DebugInfo| {
                now.fds <= base.fds + 2 && now.goroutines <= base.goroutines + 3 && now.live == 0
            };
            loop {
                let now = stats(&clean).await.unwrap();
                if idle(&now) {
                    println!(
                        "daemon fds {} -> {}, goroutines {} -> {}, sessions left {}",
                        base.fds, now.fds, base.goroutines, now.goroutines, now.sessions
                    );
                    break;
                }
                assert!(
                    deadline(Duration::ZERO) < ends_at,
                    "fds {} -> {}, goroutines {} -> {}, live {}",
                    base.fds,
                    now.fds,
                    base.goroutines,
                    now.goroutines,
                    now.live
                );
                sleep(Duration::from_millis(50)).await;
            }
            no_stray_groups(&pgids(&daemon.state)).await.unwrap();
        });
    }
}
