//! The temporary home and the Go program built from this checkout. The `kira-headless` tests
//! include this file too, so it holds only what both use.

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The tests share the machine, but the latency one takes it alone.
pub(crate) static MACHINE: RwLock<()> = RwLock::new(());

pub(crate) fn shared() -> RwLockReadGuard<'static, ()> {
    MACHINE.read().unwrap_or_else(PoisonError::into_inner)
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
