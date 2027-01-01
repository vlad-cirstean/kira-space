//! Applying a policy to a launch. [`SystemEnforcer`] is this machine's; flow tests use the fake of
//! the `testkit` feature.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use futures_util::stream::FuturesUnordered;
use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_files::{Perm, Service, WriteOptions};
use kira_process::tool::{self, ToolError, first_line_bounded};
use kira_svc_agents::headless::{DEFAULT_SANDBOX_BIN, SandboxExec};
use kira_svc_agents::lookup::Environ;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::denials::{Hub, OnDenial};
use crate::error::SandboxError;
use crate::launch;
use crate::owner::{NetworkMode, split_hosts};
use crate::policy::{Policy, join};
use crate::profile::profile;
use crate::proxy::{Dial, HostAllowlist, Proxy, ProxyUrl};
use crate::runtime::Runtime;
use crate::watcher::{self, LogStream, Processes, UnifiedLog, Watcher};

/// The catalog key shown when the system cannot enforce a profile.
pub const NOT_ENFORCED_KEY: &str = "backend.space.ade.sandbox.notEnforced.body";
/// The catalog key shown when the system cannot enforce a script's profile.
pub const NOT_ENFORCED_SCRIPT_KEY: &str = "backend.space.ade.sandbox.notEnforcedScript.body";

const COMPILE_LIMIT: Duration = Duration::from_secs(5);
const MAX_DETAIL: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    pub enforced: bool,
    /// The catalog key that says why not.
    pub reason: Option<&'static str>,
}

/// What a launch gets. No `Debug`: the environment can hold the run's proxy token.
#[derive(Clone, Default)]
pub struct Prepared {
    pub profile: String,
    /// Written only where the profile is enforced.
    pub profile_path: Option<String>,
    /// The wrapper of the agent's command; `None` where the profile is not enforced, and then the
    /// launch sets `env` itself.
    pub exec: Option<SandboxExec>,
    pub env: Vec<(String, String)>,
    /// The agent's permission flags, the second layer.
    pub add_dirs: Vec<String>,
    pub disallowed: Vec<String>,
}

/// Ends the watch of a run, and with it its proxy token, when dropped.
#[must_use]
pub struct WatchGuard(Option<Box<dyn FnOnce() + Send>>);

impl WatchGuard {
    pub(crate) fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(stop)))
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            stop();
        }
    }
}

pub trait Enforcer: Send + Sync {
    fn support(&self) -> Support;

    /// A failure releases what this registered, and the launch must fail with it.
    fn prepare<'a>(
        &'a self,
        policy: &'a Policy,
        runtime: &'a Runtime,
    ) -> BoxFuture<'a, Result<Prepared, SandboxError>>;

    /// Reports the refusals of the process tree at `pid` until the guard is dropped.
    fn watch(&self, pid: i32, run_id: &str, on: OnDenial) -> WatchGuard;

    /// Drops what [`Enforcer::prepare`] registered. Safe to repeat, and for a run that never
    /// reached [`Enforcer::watch`].
    fn release(&self, run_id: &str);
}

type Job = BoxFuture<'static, ()>;
type ProxySlot = Arc<Mutex<Option<Arc<Proxy>>>>;

pub struct SystemEnforcer {
    enforced: bool,
    sandbox_bin: PathBuf,
    environ: Environ,
    dial: Arc<dyn Dial>,
    hub: Arc<Hub>,
    proxy: ProxySlot,
    watcher: Arc<Watcher>,
    jobs: mpsc::UnboundedSender<Job>,
    stop: CancellationToken,
}

impl SystemEnforcer {
    /// The proxy and the log reader run inside the second value, which has to be driven on the
    /// runtime until `stop`. Neither starts before a run needs it.
    pub fn new(
        environ: Environ,
        clock: Arc<dyn Clock>,
        dial: Arc<dyn Dial>,
        stop: CancellationToken,
    ) -> (Arc<Self>, impl Future<Output = ()> + Send + 'static) {
        let machine = Machine {
            enforced: cfg!(target_os = "macos"),
            sandbox_bin: PathBuf::from(DEFAULT_SANDBOX_BIN),
            processes: Arc::new(watcher::System),
            log: Arc::new(UnifiedLog),
        };
        Self::on(machine, environ, clock, dial, stop)
    }

    fn on(
        machine: Machine,
        environ: Environ,
        clock: Arc<dyn Clock>,
        dial: Arc<dyn Dial>,
        stop: CancellationToken,
    ) -> (Arc<Self>, impl Future<Output = ()> + Send + 'static) {
        let hub = Arc::new(Hub::new(clock));
        let (jobs, received) = mpsc::unbounded_channel();
        let enforcer = Arc::new(Self {
            enforced: machine.enforced,
            sandbox_bin: machine.sandbox_bin,
            environ,
            dial,
            watcher: Watcher::new(Arc::clone(&hub), machine.processes, machine.log),
            hub,
            proxy: ProxySlot::default(),
            jobs,
            stop: stop.clone(),
        });
        (enforcer, drive(received, stop))
    }

    /// Registers the run: the agent's model API hosts, and the owner's when it set any.
    fn register(
        &self,
        policy: &Policy,
        runtime: &Runtime,
    ) -> Result<(ProxyUrl, u16), SandboxError> {
        let environ = (self.environ)();
        let getenv = |name: &str| {
            kira_process::env_value(&environ, name)
                .and_then(|value| value.to_str())
                .map(str::to_owned)
        };
        let mut allow = runtime
            .provider
            .as_ref()
            .map_or_else(HostAllowlist::default, |agent| {
                let hosts = agent.api_hosts(&getenv);
                HostAllowlist {
                    exact: hosts.exact,
                    suffixes: hosts.suffixes,
                }
            });
        if policy.network == NetworkMode::Allowlist {
            let (exact, suffixes) = split_hosts(&policy.hosts);
            allow.exact.extend(exact);
            allow.suffixes.extend(suffixes);
        }
        let proxy = self.proxy(&getenv)?;
        let url = proxy
            .register(&policy.run_id, allow)
            .map_err(|error| SandboxError::Proxy(std::io::Error::other(error)))?;
        Ok((url, proxy.port()))
    }

    fn proxy(&self, getenv: &dyn Fn(&str) -> Option<String>) -> Result<Arc<Proxy>, SandboxError> {
        let mut slot = lock(&self.proxy);
        if let Some(proxy) = slot.as_ref() {
            return Ok(Arc::clone(proxy));
        }
        let stopped = || SandboxError::Proxy(std::io::Error::other("stopped"));
        if self.stop.is_cancelled() {
            return Err(stopped());
        }
        // The value can hold a password, so only its name is logged.
        if ["HTTPS_PROXY", "https_proxy"]
            .iter()
            .any(|name| getenv(name).is_some_and(|value| !value.is_empty()))
        {
            tracing::warn!(
                scope = "agentsandbox",
                "sandbox: HTTPS_PROXY is set; allowed hosts are dialled directly"
            );
        }
        let (proxy, serving) = Proxy::start(
            Arc::clone(&self.hub),
            Arc::clone(&self.dial),
            self.stop.clone(),
        )
        .map_err(SandboxError::Proxy)?;
        self.jobs.send(Box::pin(serving)).map_err(|_| stopped())?;
        *slot = Some(Arc::clone(&proxy));
        Ok(proxy)
    }

    async fn apply(&self, policy: &Policy, runtime: &Runtime) -> Result<Prepared, SandboxError> {
        let mut policy = policy.clone();
        let proxy = if policy.network_on() {
            None
        } else {
            let (url, port) = self.register(&policy, runtime)?;
            // The profile admits loopback only on the run's ports, the proxy's included.
            policy.ports.push(port);
            Some(url)
        };
        let flags = launch::flags(&policy, runtime);
        let mut prepared = Prepared {
            profile: profile(&policy, runtime)?,
            env: launch::env(&policy, runtime, proxy.as_ref()),
            add_dirs: flags.add_dirs,
            disallowed: flags.disallowed,
            ..Prepared::default()
        };
        if !self.enforced {
            return Ok(prepared);
        }
        if Service::host().stat(&self.sandbox_bin).is_err() {
            return Err(SandboxError::NoSandboxExec);
        }
        let path = join(&policy.scratch, "profile.sb");
        let options = WriteOptions {
            mode: Some(0o600),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        Service::host_private().write(Path::new(&path), prepared.profile.as_bytes(), &options)?;
        self.check_profile(&path).await?;
        prepared.profile_path = Some(path.clone());
        prepared.exec = Some(SandboxExec {
            bin: (self.sandbox_bin != Path::new(DEFAULT_SANDBOX_BIN))
                .then(|| self.sandbox_bin.clone()),
            profile: path,
            env: prepared.env.clone(),
            unset: launch::harden_unset(&policy),
        });
        Ok(prepared)
    }

    /// Runs the profile on a program that does nothing, so a promised policy never drops.
    async fn check_profile(&self, path: &str) -> Result<(), SandboxError> {
        let invalid = |detail: &str| {
            SandboxError::ProfileInvalid(first_line_bounded(detail, MAX_DETAIL).to_owned())
        };
        let cancel = CancellationToken::new();
        let args = ["-f", path, "/usr/bin/true"];
        let run = tool::run_io(&cancel, &self.sandbox_bin, &args, None, None, &[]);
        let Ok(output) = tokio::time::timeout(COMPILE_LIMIT, run).await else {
            return Err(invalid(""));
        };
        match output.result {
            Ok(()) => Ok(()),
            Err(ToolError::Exit { stderr, .. }) if !stderr.is_empty() => Err(invalid(&stderr)),
            Err(_) => Err(invalid(&String::from_utf8_lossy(&output.stdout))),
        }
    }
}

/// What differs between machines.
struct Machine {
    enforced: bool,
    sandbox_bin: PathBuf,
    processes: Arc<dyn Processes>,
    log: Arc<dyn LogStream>,
}

/// Releases a run unless its preparation got through, also when the caller drops it.
struct Rollback<'a> {
    enforcer: &'a SystemEnforcer,
    run_id: Option<&'a str>,
}

impl Drop for Rollback<'_> {
    fn drop(&mut self) {
        if let Some(run_id) = self.run_id {
            self.enforcer.release(run_id);
        }
    }
}

impl Enforcer for SystemEnforcer {
    fn support(&self) -> Support {
        Support {
            enforced: self.enforced,
            reason: (!self.enforced).then_some(NOT_ENFORCED_KEY),
        }
    }

    fn prepare<'a>(
        &'a self,
        policy: &'a Policy,
        runtime: &'a Runtime,
    ) -> BoxFuture<'a, Result<Prepared, SandboxError>> {
        Box::pin(async move {
            let mut rollback = Rollback {
                enforcer: self,
                run_id: Some(&policy.run_id),
            };
            let prepared = self.apply(policy, runtime).await?;
            rollback.run_id = None;
            Ok(prepared)
        })
    }

    fn watch(&self, pid: i32, run_id: &str, on: OnDenial) -> WatchGuard {
        self.hub.add(run_id, on);
        // The log exists only where the profile is enforced.
        if self.enforced
            && let Some(reading) = self.watcher.watch(pid, run_id, &self.stop)
            && self.jobs.send(Box::pin(reading)).is_err()
        {
            tracing::warn!(scope = "agentsandbox", "sandbox: stopped, no denial log");
        }
        let (hub, watcher, proxy) = (
            Arc::clone(&self.hub),
            Arc::clone(&self.watcher),
            Arc::clone(&self.proxy),
        );
        let run_id = run_id.to_owned();
        WatchGuard::new(move || {
            watcher.release(&run_id);
            hub.remove(&run_id);
            if let Some(proxy) = lock(&proxy).as_ref() {
                proxy.release(&run_id);
            }
        })
    }

    fn release(&self, run_id: &str) {
        if let Some(proxy) = lock(&self.proxy).as_ref() {
            proxy.release(run_id);
        }
    }
}

/// Runs the proxy and log reader futures. Each ends on `stop`.
async fn drive(mut jobs: mpsc::UnboundedReceiver<Job>, stop: CancellationToken) {
    let mut running = FuturesUnordered::new();
    loop {
        tokio::select! {
            () = stop.cancelled() => break,
            Some(job) = jobs.recv() => running.push(job),
            Some(()) = running.next(), if !running.is_empty() => {}
        }
    }
    jobs.close();
    while running.next().await.is_some() {}
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use kira_base::clock::SystemClock;

    use super::*;
    use crate::proxy::Direct;

    struct Silent;

    impl Processes for Silent {
        fn parents(&self) -> std::collections::HashMap<i32, i32> {
            std::collections::HashMap::new()
        }
    }

    /// An enforcing machine whose `sandbox-exec` is `script`.
    fn enforcer(dir: &Path, script: &str) -> Arc<SystemEnforcer> {
        let sandbox_bin = dir.join("sandbox-exec");
        fs::write(&sandbox_bin, script).expect("script");
        fs::set_permissions(&sandbox_bin, fs::Permissions::from_mode(0o755)).expect("mode");
        let machine = Machine {
            enforced: true,
            sandbox_bin,
            processes: Arc::new(Silent),
            log: Arc::new(UnifiedLog),
        };
        let environ: Environ = Arc::new(Vec::new);
        let stop = CancellationToken::new();
        let (enforcer, driver) = SystemEnforcer::on(
            machine,
            environ,
            Arc::new(SystemClock),
            Arc::new(Direct),
            stop,
        );
        tokio::spawn(driver);
        enforcer
    }

    fn offline(scratch: &Path) -> Policy {
        Policy {
            run_id: "run-1".to_owned(),
            scratch: scratch.to_str().expect("text path").to_owned(),
            cache: "/cache".to_owned(),
            ..Policy::default()
        }
    }

    fn held(enforcer: &SystemEnforcer) -> usize {
        lock(&enforcer.proxy)
            .as_ref()
            .map_or(0, |proxy| proxy.held())
    }

    #[tokio::test]
    async fn a_refused_profile_releases_the_run() {
        let temp = tempfile::tempdir().expect("temporary folder");
        let enforcer = enforcer(temp.path(), "#!/bin/sh\necho 'no such rule' >&2\nexit 65\n");
        let policy = offline(temp.path());
        let refused = enforcer.prepare(&policy, &Runtime::default()).await;
        assert!(
            matches!(&refused, Err(SandboxError::ProfileInvalid(detail)) if detail == "no such rule")
        );
        assert_eq!(held(&enforcer), 0);
    }

    #[tokio::test]
    async fn a_launch_is_wrapped_and_released() {
        let temp = tempfile::tempdir().expect("temporary folder");
        let enforcer = enforcer(temp.path(), "#!/bin/sh\nexit 0\n");
        let policy = offline(temp.path());
        let prepared = enforcer
            .prepare(&policy, &Runtime::default())
            .await
            .expect("prepared");
        let exec = prepared.exec.expect("a wrapper");
        let written = fs::metadata(&exec.profile).expect("profile file");
        assert_eq!(written.permissions().mode() & 0o777, 0o600);
        assert!(prepared.env.iter().any(|(name, _)| name == "HTTPS_PROXY"));
        assert_eq!(held(&enforcer), 1);
        drop(enforcer.watch(1, "run-1", Arc::new(|_| {})));
        assert_eq!(held(&enforcer), 0);
    }
}
