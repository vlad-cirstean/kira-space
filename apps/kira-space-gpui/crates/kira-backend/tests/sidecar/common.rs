//! A real sidecar on a temporary home, built from this checkout.

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use kira_backend::fake::FakeHost;
use kira_backend::{Backend, StartError, StartOptions, start};

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The tests share the machine, but the latency one takes it alone.
static MACHINE: RwLock<()> = RwLock::new(());

pub(crate) fn shared() -> RwLockReadGuard<'static, ()> {
    MACHINE.read().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn alone() -> RwLockWriteGuard<'static, ()> {
    MACHINE.write().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn repo_root() -> TestResult<PathBuf> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    Ok(manifest.join("../../../..").canonicalize()?)
}

/// The `kira-backend` binary, built once per test process.
pub(crate) fn sidecar() -> TestResult<PathBuf> {
    static BUILT: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    BUILT
        .get_or_init(|| build().map_err(|error| error.to_string()))
        .clone()
        .map_err(Into::into)
}

fn build() -> TestResult<PathBuf> {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kira-backend");
    // Renamed into place, so a test running elsewhere never sees half a binary.
    let partial = out.with_extension(std::process::id().to_string());
    let status = Command::new("go")
        // `kiratest`: the backend reads its options document (`KIRA_TEST_OPTIONS`).
        .args(["build", "-tags", "server,kiratest", "-o"])
        .arg(&partial)
        .arg("./apps/kira-space/cmd/kira-backend")
        .current_dir(repo_root()?)
        .status()?;
    if !status.success() {
        return Err(format!("go build of kira-backend: {status}").into());
    }
    fs::rename(&partial, &out)?;
    Ok(out)
}

fn on_path(program: &str) -> TestResult<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|directory| directory.join(program))
        .find(|path| path.is_file())
        .ok_or_else(|| format!("{program} is not on PATH").into())
}

/// A temporary home: nothing of the user's, and no `gh`, `az`, `acli` or `docker` on `PATH`.
pub(crate) struct Home {
    /// Short, since unix socket paths under it have a length limit.
    pub(crate) root: PathBuf,
}

impl Home {
    pub(crate) fn new() -> TestResult<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "kb-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::remove_dir_all(&root).ok();
        for directory in ["home", "bin", "work"] {
            fs::create_dir_all(root.join(directory))?;
        }
        for program in ["git", "sh", "bash"] {
            std::os::unix::fs::symlink(on_path(program)?, root.join("bin").join(program))?;
        }
        fs::write(
            root.join("home/.gitconfig"),
            "[user]\n\tname = Flow Test\n\temail = flow@example.test\n[init]\n\tdefaultBranch = main\n",
        )?;
        // The phone server takes loopback for the trusted LAN.
        fs::write(
            root.join("options.json"),
            r#"{"version":1,"phone":{"network":"loopback"}}"#,
        )?;
        Ok(Self { root })
    }

    pub(crate) fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// `env -i` in front of the binary, so nothing of this process's environment reaches it.
    pub(crate) fn environment(&self) -> Vec<OsString> {
        let entry = |name: &str, value: PathBuf| {
            let mut entry = OsString::from(format!("{name}="));
            entry.push(value);
            entry
        };
        vec![
            "-i".into(),
            entry("HOME", self.root.join("home")),
            entry("KIRA_SPACE_HOME", self.root.join("space")),
            entry("PATH", self.root.join("bin")),
            entry("GIT_CONFIG_GLOBAL", self.root.join("home/.gitconfig")),
            "GIT_CONFIG_NOSYSTEM=1".into(),
            "KIRA_INSECURE_SECRETS=1".into(),
            "KIRA_TEST_SIDECAR=1".into(),
            entry("KIRA_TEST_OPTIONS", self.root.join("options.json")),
            "TZ=UTC".into(),
        ]
    }

    pub(crate) fn options(&self, host: Arc<FakeHost>) -> TestResult<StartOptions> {
        let mut options = StartOptions::new("/usr/bin/env", env!("CARGO_PKG_VERSION"));
        options.args = self.environment();
        options.args.push(sidecar()?.into());
        options.host = Some(host);
        Ok(options)
    }

    pub(crate) fn start(
        &self,
        host: Arc<FakeHost>,
    ) -> TestResult<Result<Arc<dyn Backend>, StartError>> {
        Ok(start(self.options(host)?))
    }

    /// The processes still carrying this home in their environment: the sidecar and its children.
    pub(crate) fn processes(&self) -> TestResult<Vec<String>> {
        let marker = format!("KIRA_SPACE_HOME={}", self.root.join("space").display());
        let mut found = Vec::new();
        for process in fs::read_dir("/proc")? {
            let path = process?.path();
            // Gone or not ours: not one of this home's.
            let Ok(environment) = fs::read(path.join("environ")) else {
                continue;
            };
            if environment
                .split(|byte| *byte == 0)
                .any(|entry| entry == marker.as_bytes())
            {
                found.push(path.display().to_string());
            }
        }
        Ok(found)
    }

    pub(crate) fn git(&self, directory: &Path, args: &[&str]) -> TestResult {
        let status = Command::new("git")
            .args(args)
            .current_dir(directory)
            .env("GIT_CONFIG_GLOBAL", self.root.join("home/.gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("git {args:?}: {status}").into())
        }
    }

    /// A repository with one commit per subject, each adding a file.
    pub(crate) fn repository(&self, name: &str, subjects: &[&str]) -> TestResult<PathBuf> {
        let path = self.work().join(name);
        fs::create_dir_all(&path)?;
        self.git(&path, &["init", "-q"])?;
        for (index, subject) in subjects.iter().enumerate() {
            fs::write(
                path.join(format!("file{index}.txt")),
                format!("{subject}\n"),
            )?;
            self.git(&path, &["add", "-A"])?;
            self.git(&path, &["commit", "-qm", subject])?;
        }
        Ok(path)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        // A leftover temporary directory does not fail a test.
        fs::remove_dir_all(&self.root).ok();
    }
}

/// Waits for `probe` to give a value.
pub(crate) fn eventually<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> TestResult<T> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = probe() {
            return Ok(value);
        }
        if Instant::now() > deadline {
            return Err(format!("timed out waiting for {what}").into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What a `Mutex` in a test holds, whether or not another test thread panicked.
pub(crate) fn locked<T: Clone>(value: &Mutex<T>) -> T {
    value.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
