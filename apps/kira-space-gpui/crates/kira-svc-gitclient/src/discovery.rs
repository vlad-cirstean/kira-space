//! Finds the user's git, asks its version and says whether Kira can use it.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_process::locate::{Located, is_executable, locate};
use kira_process::probe::{
    Cache, Fault, Output as Probed, PathLocator, REASON_CANCELLED, homebrew_paths,
    parse_version_line, step, timeout_reason, version_less,
};
use kira_service::{BoxFuture, Clock};
use kira_wire::gitclient::GitStatus;
use tokio_util::sync::CancellationToken;

use crate::run::{Call, Runner, Spec};

/// `git merge-tree --write-tree` makes conflict prediction exact from this version.
pub const REQUIRED_VERSION: &str = "2.38.0";
/// The setting a too old git is fixed with.
const SETTING_ID: &str = "git.path";
/// macOS answers this path with an installer dialog when the Command Line Tools are missing.
const SHIM: &str = "/usr/bin/git";
/// `app.init` and `repo.open` share one probe; an upgrade is still seen soon.
const TTL: Duration = Duration::from_secs(30);
/// A wedged binary would hang `app.init`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// Where git is: the first usable candidate and every path considered, `configured` first.
pub trait GitLocator: Send + Sync {
    fn locate<'a>(&'a self, configured: &'a str) -> BoxFuture<'a, Located>;
}

impl GitLocator for PathLocator {
    fn locate<'a>(&'a self, configured: &'a str) -> BoxFuture<'a, Located> {
        let found = kira_process::probe::Locator::locate(self, configured);
        Box::pin(async move { found })
    }
}

type ToolsCheck = Box<dyn Fn() -> BoxFuture<'static, bool> + Send + Sync>;

/// The setting, `PATH`, Homebrew, then `/usr/bin/git` behind `xcode-select -p`. A `PATH` hit on
/// that shim falls through to the gated step.
pub struct DarwinLocator {
    /// `None` reads this process's `PATH` at each call.
    path: Option<OsString>,
    homebrew: Vec<PathBuf>,
    shim: PathBuf,
    tools_installed: ToolsCheck,
}

impl Default for DarwinLocator {
    fn default() -> Self {
        Self {
            path: None,
            homebrew: homebrew_paths("git"),
            shim: SHIM.into(),
            // Any failure counts as not installed, the safe direction.
            tools_installed: Box::new(|| {
                Box::pin(async {
                    let never = CancellationToken::new();
                    let select = Path::new("xcode-select");
                    kira_process::tool::run(&never, select, &["-p"])
                        .await
                        .is_ok()
                })
            }),
        }
    }
}

impl DarwinLocator {
    async fn search(&self, configured: &str) -> Located {
        let mut probed = Vec::new();
        if !configured.is_empty() {
            probed.push(configured.to_owned());
            if is_executable(Path::new(configured)) {
                return Located {
                    path: Some(configured.into()),
                    probed,
                };
            }
        }
        let path = self.path.clone().or_else(|| std::env::var_os("PATH"));
        let mut found = locate("git", path.as_deref(), &self.homebrew);
        if found.path.as_deref().is_some_and(|hit| self.is_shim(hit)) {
            found = locate("git", None, &self.homebrew);
        }
        probed.append(&mut found.probed);
        if found.path.is_some() {
            return Located {
                path: found.path,
                probed,
            };
        }
        let shim = self.shim.display().to_string();
        if !(self.tools_installed)().await {
            probed.push(format!(
                "{shim} (skipped: Xcode Command Line Tools not installed)"
            ));
            return Located { path: None, probed };
        }
        probed.push(shim);
        let path = is_executable(&self.shim).then(|| self.shim.clone());
        Located { path, probed }
    }

    fn is_shim(&self, hit: &Path) -> bool {
        kira_base::path::clean(hit.as_os_str().as_bytes()) == self.shim.as_os_str().as_bytes()
    }
}

impl GitLocator for DarwinLocator {
    fn locate<'a>(&'a self, configured: &'a str) -> BoxFuture<'a, Located> {
        Box::pin(self.search(configured))
    }
}

/// A platform without discovery yet.
struct Unsupported;

impl GitLocator for Unsupported {
    fn locate<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Located> {
        let why = format!(
            "git discovery is not implemented on {} yet",
            std::env::consts::OS
        );
        Box::pin(async move {
            Located {
                path: None,
                probed: vec![why],
            }
        })
    }
}

/// What a shipped build locates git with.
pub fn platform_locator() -> Box<dyn GitLocator> {
    if cfg!(target_os = "macos") {
        Box::<DarwinLocator>::default()
    } else {
        Box::new(Unsupported)
    }
}

/// For builds that run a real git off macOS, which are tests; no shipped build uses it.
pub fn host_locator() -> Box<dyn GitLocator> {
    if cfg!(target_os = "macos") {
        platform_locator()
    } else {
        Box::new(PathLocator::new("git", Vec::new()))
    }
}

/// Status of git per configured path, cached for 30 s.
pub struct Discovery {
    locator: Box<dyn GitLocator>,
    runner: Arc<dyn Runner>,
    cache: Cache<GitStatus>,
    version_timeout: Duration,
}

impl Discovery {
    pub fn new(
        locator: Box<dyn GitLocator>,
        runner: Arc<dyn Runner>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            locator,
            runner,
            cache: Cache::new(clock, |_| TTL),
            version_timeout: VERSION_TIMEOUT,
        }
    }

    /// `configured` empty means discovery. The verdict of a cancelled caller is not cached.
    pub async fn status(&self, call: &Call, configured: &str) -> GitStatus {
        let (_caller, cancel) = call.ctx.cancellable();
        self.cache
            .get(&cancel, configured, || {
                self.probe(call, &cancel, configured)
            })
            .await
    }

    async fn probe(&self, call: &Call, cancel: &CancellationToken, configured: &str) -> GitStatus {
        let found = self.locator.locate(configured).await;
        let Some(git) = found.path else {
            return GitStatus {
                kind: "notFound".into(),
                probed: found.probed,
                ..GitStatus::default()
            };
        };
        let path = git.display().to_string();
        let unusable = |reason: String| GitStatus {
            kind: "unusable".into(),
            path: path.clone(),
            reason,
            ..GitStatus::default()
        };
        let limit = self.version_timeout;
        let (output, fault) = step(cancel, limit, |ends| self.version(call, &git, ends)).await;
        match fault {
            Some(Fault::Timeout) => {
                return unusable(timeout_reason("git --version", limit));
            }
            Some(Fault::Cancelled) => return unusable(REASON_CANCELLED.into()),
            Some(Fault::Start(error)) => return unusable(error.to_string()),
            Some(Fault::Exit) => {
                return unusable(String::from_utf8_lossy(&output.stderr).trim().into());
            }
            None => {}
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let Some(version) = parse_version_line(&text, "git") else {
            return unusable(format!(
                "could not parse `git --version` output: {}",
                text.trim()
            ));
        };
        if version_less(version, REQUIRED_VERSION) {
            return GitStatus {
                kind: "tooOld".into(),
                path: path.clone(),
                detected: version.into(),
                required: REQUIRED_VERSION.into(),
                setting_id: SETTING_ID.into(),
                ..GitStatus::default()
            };
        }
        GitStatus {
            kind: "ok".into(),
            path: path.clone(),
            version: version.into(),
            ..GitStatus::default()
        }
    }

    async fn version(
        &self,
        call: &Call,
        git: &Path,
        ends: CancellationToken,
    ) -> Result<Probed, crate::errors::RunError> {
        let (ctx, stop) = call.ctx.cancellable();
        let call = Call {
            ctx,
            ..call.clone()
        };
        let spec = Spec {
            args: vec!["--version".into()],
            read_only: true,
            ..Spec::default()
        };
        let mut running = self.runner.run(&call, git, spec);
        let ran = tokio::select! {
            ran = &mut running => ran,
            () = ends.cancelled() => {
                stop.cancel();
                running.await
            }
        };
        ran.map(|output| Probed {
            stdout: output.stdout,
            stderr: output.stderr,
            exit_code: output.code,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Instant;

    use kira_service::testkit;
    use kira_service::{Ctx, SystemClock};

    use super::*;
    use crate::errors::{ErrorKind, RunError};
    use crate::run::{Input, Output, Process};

    struct Fixed(Option<&'static str>, Vec<&'static str>);

    impl GitLocator for Fixed {
        fn locate<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Located> {
            let found = Located {
                path: self.0.map(PathBuf::from),
                probed: self.1.iter().map(|&p| p.to_owned()).collect(),
            };
            Box::pin(async move { found })
        }
    }

    #[derive(Default)]
    struct Fake {
        stdout: Mutex<&'static str>,
        fails: bool,
        /// Ends only with the call's cancel.
        blocks: AtomicBool,
        calls: AtomicU32,
    }

    impl Fake {
        fn printing(stdout: &'static str) -> Arc<Self> {
            Arc::new(Self {
                stdout: Mutex::new(stdout),
                ..Self::default()
            })
        }

        fn calls(&self) -> u32 {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl Runner for Fake {
        fn run<'a>(
            &'a self,
            call: &'a Call,
            _: &'a Path,
            spec: Spec,
        ) -> BoxFuture<'a, Result<Output, RunError>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                if self.blocks.load(Ordering::SeqCst) {
                    call.ctx.cancelled().await;
                    return Err(RunError::cancelled(&spec.args));
                }
                if self.fails {
                    return Err(RunError::new(
                        ErrorKind::Unknown,
                        &spec.args,
                        Some(std::io::ErrorKind::PermissionDenied.into()),
                    ));
                }
                Ok(Output {
                    stdout: self.stdout.lock().expect("lock").as_bytes().to_vec(),
                    ..Output::default()
                })
            })
        }

        fn start<'a>(
            &'a self,
            _: &'a Call,
            _: &'a Path,
            spec: Spec,
            _: Input,
        ) -> BoxFuture<'a, Result<Process, RunError>> {
            Box::pin(async move { Err(RunError::cancelled(&spec.args)) })
        }
    }

    struct Manual(Mutex<Instant>);

    impl Manual {
        fn new() -> Arc<Self> {
            Arc::new(Self(Mutex::new(SystemClock.instant())))
        }

        fn advance(&self, by: Duration) {
            *self.0.lock().expect("clock") += by;
        }
    }

    impl Clock for Manual {
        fn now(&self) -> jiff::ZonedDateTime {
            SystemClock.now()
        }

        fn instant(&self) -> Instant {
            *self.0.lock().expect("clock")
        }
    }

    fn with_ctx<T: Send + 'static, F: Future<Output = T> + Send + 'static>(
        test: impl FnOnce(Ctx) -> F,
    ) -> T {
        let (_backend, ctx) = testkit::start(Vec::new()).expect("backend");
        testkit::wait(&ctx, test(ctx.clone())).expect("the scenario ends")
    }

    const GIT: &str = "/usr/bin/git";

    fn discovery(locator: Fixed, runner: Arc<Fake>) -> Discovery {
        Discovery::new(Box::new(locator), runner, Manual::new())
    }

    fn status_of(locator: Fixed, runner: Arc<Fake>) -> GitStatus {
        with_ctx(|ctx| async move { discovery(locator, runner).status(&Call::new(ctx), "").await })
    }

    #[test]
    fn not_found_lists_what_was_probed() {
        let status = status_of(Fixed(None, vec!["a", "b"]), Fake::printing(""));
        assert_eq!(status.kind, "notFound");
        assert_eq!(status.probed, ["a", "b"]);
    }

    #[test]
    fn a_git_below_the_floor_is_too_old() {
        let git = Fake::printing("git version 2.30.1\n");
        let status = status_of(Fixed(Some(GIT), vec![]), git);
        assert_eq!(status.kind, "tooOld");
        assert_eq!(status.detected, "2.30.1");
        assert_eq!(status.required, REQUIRED_VERSION);
        assert_eq!(status.setting_id, SETTING_ID);
    }

    #[test]
    fn a_recent_git_is_ok() {
        let git = Fake::printing("git version 2.42.0\n");
        let status = status_of(Fixed(Some("/opt/homebrew/bin/git"), vec![]), git);
        assert_eq!(
            (
                status.kind.as_str(),
                status.version.as_str(),
                status.path.as_str()
            ),
            ("ok", "2.42.0", "/opt/homebrew/bin/git")
        );
    }

    #[test]
    fn a_start_failure_is_unusable() {
        let git = Arc::new(Fake {
            fails: true,
            ..Fake::default()
        });
        let status = status_of(Fixed(Some(GIT), vec![]), git);
        assert_eq!(status.kind, "unusable");
        assert!(!status.reason.is_empty());
    }

    #[test]
    fn an_unreadable_version_is_unusable() {
        let status = status_of(Fixed(Some(GIT), vec![]), Fake::printing("garbage\n"));
        assert_eq!(status.kind, "unusable");
    }

    #[test]
    fn a_silent_version_probe_times_out() {
        let git = Arc::new(Fake {
            blocks: AtomicBool::new(true),
            ..Fake::default()
        });
        let status = with_ctx(|ctx| async move {
            let mut discovery = discovery(Fixed(Some(GIT), vec![]), git);
            discovery.version_timeout = Duration::from_millis(20);
            discovery.status(&Call::new(ctx), "").await
        });
        let limit = Duration::from_millis(20);
        assert_eq!(status.reason, timeout_reason("git --version", limit));
    }

    #[test]
    fn a_cancelled_caller_is_not_cached_as_unusable() {
        let git = Fake::printing("git version 2.42.0\n");
        git.blocks.store(true, Ordering::SeqCst);
        let fake = git.clone();
        let (first, second) = with_ctx(|ctx| async move {
            let discovery = discovery(Fixed(Some(GIT), vec![]), fake.clone());
            let (gone, cancel) = ctx.cancellable();
            let gone = Call::new(gone);
            let (first, ()) = tokio::join!(discovery.status(&gone, ""), async {
                cancel.cancel();
            });
            fake.blocks.store(false, Ordering::SeqCst);
            (first, discovery.status(&Call::new(ctx), "").await)
        });
        assert_eq!(first.kind, "unusable");
        assert_eq!(second.kind, "ok");
        assert_eq!(git.calls(), 2);
    }

    #[test]
    fn a_status_is_reused_within_its_time_to_live() {
        probes_after(TTL - Duration::from_secs(1), 1);
    }

    #[test]
    fn a_status_is_probed_again_after_its_time_to_live() {
        probes_after(TTL + Duration::from_secs(1), 2);
    }

    fn probes_after(wait: Duration, want: u32) {
        let git = Fake::printing("git version 2.42.0\n");
        let fake = git.clone();
        with_ctx(|ctx| async move {
            let clock = Manual::new();
            let locator = Box::new(Fixed(Some(GIT), vec![]));
            let discovery = Discovery::new(locator, fake, clock.clone());
            let call = Call::new(ctx);
            discovery.status(&call, "").await;
            clock.advance(wait);
            discovery.status(&call, "").await;
        });
        assert_eq!(git.calls(), want);
    }

    #[test]
    fn a_changed_configured_path_probes_again() {
        let git = Fake::printing("git version 2.42.0\n");
        let fake = git.clone();
        with_ctx(|ctx| async move {
            let discovery = discovery(Fixed(Some(GIT), vec![]), fake);
            let call = Call::new(ctx);
            discovery.status(&call, "/a/git").await;
            discovery.status(&call, "/b/git").await;
        });
        assert_eq!(git.calls(), 2);
    }

    /// A temp tree holding executables at the names given.
    struct Tree(tempfile::TempDir);

    impl Tree {
        fn with(names: &[&str]) -> Self {
            let tree = Self(tempfile::tempdir().expect("temp dir"));
            for name in names {
                let path = tree.path(name);
                fs::create_dir_all(path.parent().expect("parent")).expect("dir");
                fs::write(&path, "#!/bin/sh\n").expect("write");
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("mode");
            }
            tree
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        fn darwin(&self, on_path: &str, tools: bool) -> (DarwinLocator, Arc<AtomicBool>) {
            let asked = Arc::new(AtomicBool::new(false));
            let seen = asked.clone();
            let locator = DarwinLocator {
                path: Some(self.path(on_path).into_os_string()),
                homebrew: vec![self.path("brew/git"), self.path("local/git")],
                shim: self.path("usr/git"),
                tools_installed: Box::new(move || {
                    seen.store(true, Ordering::SeqCst);
                    Box::pin(async move { tools })
                }),
            };
            (locator, asked)
        }
    }

    fn search(locator: &DarwinLocator, configured: &str) -> Located {
        // The fake tools check is ready at once.
        futures_util::FutureExt::now_or_never(locator.search(configured)).expect("ready at once")
    }

    #[test]
    fn the_configured_path_wins() {
        let tree = Tree::with(&["custom/git", "brew/git"]);
        let (locator, _) = tree.darwin("none", true);
        let custom = tree.path("custom/git");
        let found = search(&locator, &custom.display().to_string());
        assert_eq!(found.path, Some(custom));
    }

    #[test]
    fn a_path_hit_wins() {
        let tree = Tree::with(&["onpath/git", "brew/git"]);
        let (locator, _) = tree.darwin("onpath", true);
        assert_eq!(search(&locator, "").path, Some(tree.path("onpath/git")));
    }

    #[test]
    fn a_path_hit_on_the_shim_falls_to_the_gated_step() {
        let tree = Tree::with(&["usr/git"]);
        let (locator, asked) = tree.darwin("usr", true);
        assert_eq!(search(&locator, "").path, Some(tree.path("usr/git")));
        assert!(asked.load(Ordering::SeqCst));
    }

    #[test]
    fn the_shim_is_left_alone_without_the_command_line_tools() {
        let tree = Tree::with(&["usr/git"]);
        let (locator, _) = tree.darwin("none", false);
        let found = search(&locator, "");
        assert_eq!(found.path, None);
        let last = found.probed.last().expect("probed");
        assert!(last.contains("skipped"), "{last}");
    }

    #[test]
    fn homebrew_comes_before_the_shim() {
        let tree = Tree::with(&["local/git", "usr/git"]);
        let (locator, _) = tree.darwin("none", true);
        let found = search(&locator, "");
        assert_eq!(found.path, Some(tree.path("local/git")));
        let before = &found.probed[found.probed.len() - 2];
        assert_eq!(*before, tree.path("brew/git").display().to_string());
    }

    #[test]
    fn a_miss_lists_every_step() {
        let tree = Tree::with(&[]);
        let (locator, _) = tree.darwin("none", true);
        let found = search(&locator, "/configured/git");
        assert_eq!(found.path, None);
        assert_eq!(found.probed.len(), 5, "{:?}", found.probed);
    }
}
