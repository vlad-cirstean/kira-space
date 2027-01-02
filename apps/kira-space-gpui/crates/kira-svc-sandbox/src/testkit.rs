//! A fake [`Enforcer`] for flow tests: the real profile, and a wrapper that skips `sandbox-exec`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_files::{Perm, Service, WriteOptions};
use kira_svc_agents::headless::SandboxExec;

use crate::denials::{Denial, OnDenial};
use crate::enforcer::{Enforcer, NOT_ENFORCED_KEY, Prepared, Support, WatchGuard};
use crate::error::SandboxError;
use crate::launch;
use crate::policy::{Policy, join};
use crate::profile::profile;
use crate::runtime::Runtime;

struct Watched {
    on: OnDenial,
    counts: HashMap<(String, String), usize>,
}

#[derive(Default)]
struct State {
    policies: Vec<Policy>,
    watched: HashMap<String, Watched>,
}

#[derive(Default)]
pub struct Fake {
    /// Where the wrapper script goes.
    pub dir: PathBuf,
    /// Acts like a machine without enforcement: flags and environment, no wrapper.
    pub not_enforced: bool,
    /// Makes `prepare` fail with this detail.
    pub prepare_error: Option<String>,
    state: Arc<Mutex<State>>,
}

impl Fake {
    /// A fake whose wrapper script goes into `dir`.
    pub fn new(dir: PathBuf, not_enforced: bool) -> Self {
        Self {
            dir,
            not_enforced,
            ..Self::default()
        }
    }

    /// Reports a refusal on a watched run; false when the run is not watched.
    pub fn inject(&self, run_id: &str, mut denial: Denial) -> bool {
        let on = {
            let mut state = lock(&self.state);
            let Some(run) = state.watched.get_mut(run_id) else {
                return false;
            };
            let count = run
                .counts
                .entry((denial.op.clone(), denial.target.clone()))
                .or_insert(0);
            *count += 1;
            denial.count = *count;
            Arc::clone(&run.on)
        };
        on(denial);
        true
    }

    /// One of the watched runs.
    pub fn watched_run(&self) -> Option<String> {
        lock(&self.state).watched.keys().next().cloned()
    }

    /// The policies `prepare` was given, in order.
    pub fn policies(&self) -> Vec<Policy> {
        lock(&self.state).policies.clone()
    }

    fn apply(&self, policy: &Policy, runtime: &Runtime) -> Result<Prepared, SandboxError> {
        if let Some(detail) = &self.prepare_error {
            return Err(SandboxError::ProfileInvalid(detail.clone()));
        }
        lock(&self.state).policies.push(policy.clone());
        let flags = launch::flags(policy, runtime);
        let mut prepared = Prepared {
            profile: profile(policy, runtime)?,
            env: launch::env(policy, runtime, None),
            add_dirs: flags.add_dirs,
            disallowed: flags.disallowed,
            ..Prepared::default()
        };
        if self.not_enforced {
            return Ok(prepared);
        }
        let path = join(&policy.scratch, "profile.sb");
        let files = Service::host();
        files.write(
            Path::new(&path),
            prepared.profile.as_bytes(),
            &exactly(0o600),
        )?;
        let shim = self.dir.join("sandbox-exec-shim");
        files.write(&shim, b"#!/bin/sh\nshift 2\nexec \"$@\"\n", &exactly(0o755))?;
        prepared.profile_path = Some(path.clone());
        prepared.exec = Some(SandboxExec {
            bin: Some(shim),
            profile: path,
            env: prepared.env.clone(),
            unset: launch::harden_unset(policy),
        });
        Ok(prepared)
    }
}

fn exactly(mode: u32) -> WriteOptions {
    WriteOptions {
        mode: Some(mode),
        perm: Perm::Static,
        ..WriteOptions::default()
    }
}

impl Enforcer for Fake {
    fn support(&self) -> Support {
        Support {
            enforced: !self.not_enforced,
            reason: self.not_enforced.then_some(NOT_ENFORCED_KEY),
        }
    }

    fn prepare<'a>(
        &'a self,
        policy: &'a Policy,
        runtime: &'a Runtime,
    ) -> BoxFuture<'a, Result<Prepared, SandboxError>> {
        Box::pin(async move { self.apply(policy, runtime) })
    }

    fn watch(&self, _pid: i32, run_id: &str, on: OnDenial) -> WatchGuard {
        let watched = Watched {
            on,
            counts: HashMap::new(),
        };
        lock(&self.state).watched.insert(run_id.to_owned(), watched);
        let state = Arc::clone(&self.state);
        let run_id = run_id.to_owned();
        WatchGuard::new(move || {
            lock(&state).watched.remove(&run_id);
        })
    }

    /// The fake registers nothing per run.
    fn release(&self, _run_id: &str) {}
}
