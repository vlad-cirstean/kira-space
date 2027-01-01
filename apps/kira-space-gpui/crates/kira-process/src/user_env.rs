//! The environment of a child that runs the user's code: this process's, plus what the login
//! shell's profile adds. A Finder-launched app lacks what the profile exports.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt::{self, Write as _};
use std::io;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use crate::locate::is_executable;
use crate::run::{Env, Group, Kill, Options, Sink, Stdin, env_value, own_env, run};
use crate::shell::{DEFAULT_SHELL, interactive_argv, quote, resolve};

const MARKER: &str = "__KIRA_ENV_PROBE__";
const TIMEOUT: Duration = Duration::from_secs(5);
const GRACE: Duration = Duration::from_secs(1);
const MAX_OUT: usize = 1 << 20;

/// The toolchain locators read from the login shell: no secret, never logged.
const NAMES: [&str; 18] = [
    "PATH",
    "KUBECONFIG",
    "NVM_DIR",
    "NVM_BIN",
    "VOLTA_HOME",
    "BUN_INSTALL",
    "PNPM_HOME",
    "GOPATH",
    "GOROOT",
    "GOBIN",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "ASDF_DIR",
    "ASDF_DATA_DIR",
    "MISE_DATA_DIR",
    "PYENV_ROOT",
    "JAVA_HOME",
    "HOMEBREW_PREFIX",
];

#[derive(Debug)]
pub enum ProbeError {
    NoLoginShell,
    InvalidName(String),
    Run(io::Error),
    TimedOut,
    NoMarker,
    Short,
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLoginShell => f.write_str("loginshell: no login shell"),
            Self::InvalidName(name) => write!(f, "loginshell: invalid variable name {name:?}"),
            Self::Run(error) => write!(f, "loginshell: probe: {error}"),
            Self::TimedOut => f.write_str("loginshell: probe timed out"),
            Self::NoMarker => f.write_str("loginshell: probe printed no marker"),
            Self::Short => f.write_str("loginshell: probe output is short"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// Reads the named variables from the user's login shell. A name the shell lacks is absent.
pub async fn probe_env(
    cancel: &CancellationToken,
    names: &[&str],
) -> Result<HashMap<String, OsString>, ProbeError> {
    let shell = std::env::var_os("SHELL");
    let (shell, login) = resolve(shell.as_deref(), is_executable);
    if !login {
        return Err(ProbeError::NoLoginShell);
    }
    probe_shell(cancel, &shell, &own_env(), None, names).await
}

fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Reads the named variables from `shell -l -i` started with `env`, in a session of its own, so
/// that an interactive shell never grabs a terminal. `cancel` kills it at once.
pub async fn probe_shell(
    cancel: &CancellationToken,
    shell: &Path,
    env: &Env,
    dir: Option<&Path>,
    names: &[&str],
) -> Result<HashMap<String, OsString>, ProbeError> {
    if names.is_empty() {
        return Ok(HashMap::new());
    }
    let mut script = format!(r"printf '\n{MARKER}'");
    for name in names {
        if !valid_name(name) {
            return Err(ProbeError::InvalidName((*name).to_owned()));
        }
        // Writing to a String cannot fail.
        write!(
            script,
            r#"; if [ -n "${{{name}+x}}" ]; then printf '1%s\0' "${name}"; else printf '0\0'; fi"#
        )
        .ok();
    }
    // The script is POSIX, which fish does not read; `sh` inherits what fish exports.
    if shell.file_name().is_some_and(|name| name == "fish") {
        script = format!("exec /bin/sh -c {}", quote(&script));
    }
    let command = interactive_argv(shell, Some(&script));
    let mut out = Vec::new();
    let mut keep = |bytes: &[u8]| {
        let room = MAX_OUT.saturating_sub(out.len());
        out.extend_from_slice(&bytes[..bytes.len().min(room)]);
    };
    let exit = run(
        cancel,
        &command,
        Options {
            dir,
            env: env.clone(),
            group: Group::Session,
            stdin: Stdin::Null,
            stdout: Sink::Each(&mut keep),
            stderr: Sink::Null,
            timeout: Some(TIMEOUT),
            grace: GRACE,
            // A cancelled probe's output is dropped, and an interactive shell ignores SIGTERM.
            kill: Kill::Now,
            on_start: None,
        },
    )
    .await
    .map_err(ProbeError::Run)?;
    if exit.timed_out || exit.cancelled {
        return Err(ProbeError::TimedOut);
    }
    parse(&out, names)
}

/// The values after the last marker: start files print.
fn parse(out: &[u8], names: &[&str]) -> Result<HashMap<String, OsString>, ProbeError> {
    let at = out
        .windows(MARKER.len())
        .rposition(|window| window == MARKER.as_bytes())
        .ok_or(ProbeError::NoMarker)?;
    let parts: Vec<&[u8]> = out[at + MARKER.len()..].split(|byte| *byte == 0).collect();
    if parts.len() < names.len() {
        return Err(ProbeError::Short);
    }
    Ok(names
        .iter()
        .zip(parts)
        .filter_map(|(name, part)| {
            let value = part.strip_prefix(b"1")?;
            Some(((*name).to_owned(), OsString::from_vec(value.to_vec())))
        })
        .collect())
}

/// The user's environment, probed at most once. The owner cancels `stop` to end: the probe's shell
/// is dead before [`UserEnv::env`] returns, and later calls answer without a probe.
pub struct UserEnv {
    base: Env,
    probe: bool,
    stop: CancellationToken,
    probed: OnceCell<Env>,
}

impl UserEnv {
    /// `probe` false keeps `base` as is, plus `SHELL`.
    pub fn new(base: Env, probe: bool, stop: CancellationToken) -> Self {
        Self {
            base,
            probe,
            stop,
            probed: OnceCell::new(),
        }
    }

    /// Probes when nobody does, else waits for the one that does. A dropped caller hands the probe
    /// to the next one.
    pub async fn env(&self) -> Env {
        if !self.probe {
            return self.unprobed();
        }
        let probed = self
            .probed
            .get_or_try_init(|| async {
                if self.stop.is_cancelled() {
                    return Err(());
                }
                let env = self.resolve().await;
                if self.stop.is_cancelled() {
                    return Err(());
                }
                Ok(env)
            })
            .await;
        match probed {
            Ok(env) => env.clone(),
            Err(()) => self.unprobed(),
        }
    }

    /// The probed environment when there is one, else the base; never waits.
    pub fn current(&self) -> Env {
        if !self.probe {
            return self.unprobed();
        }
        match self.probed.get() {
            Some(env) => env.clone(),
            None if self.stop.is_cancelled() => self.unprobed(),
            None => self.base.clone(),
        }
    }

    fn unprobed(&self) -> Env {
        merge(&self.base, &HashMap::new(), &user_shell(&self.base))
    }

    async fn resolve(&self) -> Env {
        let shell = user_shell(&self.base);
        let home = env_value(&self.base, "HOME").filter(|home| !home.is_empty());
        let dir = home.map_or_else(|| PathBuf::from("/"), PathBuf::from);
        match probe_shell(&self.stop, &shell, &self.base, Some(&dir), &NAMES).await {
            Ok(probed) => merge(&self.base, &probed, &shell),
            Err(error) => {
                if !self.stop.is_cancelled() {
                    tracing::warn!(
                        scope = "loginshell",
                        err = %error,
                        "shell environment probe failed"
                    );
                }
                merge(&self.base, &HashMap::new(), &shell)
            }
        }
    }
}

fn usable(shell: &Path) -> bool {
    shell.is_absolute() && is_executable(shell)
}

/// `SHELL` of `base` when absolute and executable, else the passwd shell of the own uid, else
/// [`DEFAULT_SHELL`].
fn user_shell(base: &Env) -> PathBuf {
    if let Some(shell) = env_value(base, "SHELL").map(PathBuf::from)
        && usable(&shell)
    {
        return shell;
    }
    match passwd_shell(rustix::process::getuid().as_raw()) {
        Some(shell) if usable(&shell) => shell,
        _ => PathBuf::from(DEFAULT_SHELL),
    }
}

fn passwd_shell(uid: u32) -> Option<PathBuf> {
    let passwd = std::fs::read(Path::new("/etc/passwd")).ok()?;
    let want = uid.to_string();
    passwd.split(|byte| *byte == b'\n').find_map(|line| {
        let fields: Vec<&[u8]> = line.split(|byte| *byte == b':').collect();
        (fields.len() == 7 && fields[2] == want.as_bytes())
            .then(|| PathBuf::from(OsStr::from_bytes(fields[6])))
    })
}

fn has(env: &Env, name: &str) -> bool {
    env_value(env, name).is_some()
}

/// Drops every entry of `name` for the one given.
fn replace(env: &mut Env, name: &str, value: OsString) {
    env.retain(|(key, _)| key != name);
    env.push((name.into(), value));
}

/// `PATH`: the login shell's entries, then the base's, no repeats, no empties. Any other probed
/// name only fills a gap, and so does `SHELL`.
fn merge(base: &Env, probed: &HashMap<String, OsString>, shell: &Path) -> Env {
    let mut out = base.clone();
    if let Some(login) = probed.get("PATH").filter(|path| !path.is_empty()) {
        let rest = env_value(base, "PATH").unwrap_or_default();
        let mut seen = HashSet::new();
        let entries: Vec<&[u8]> = [login.as_bytes(), rest.as_bytes()]
            .into_iter()
            .flat_map(|list| list.split(|byte| *byte == b':'))
            .filter(|entry| !entry.is_empty() && seen.insert(*entry))
            .collect();
        let joined = OsString::from_vec(entries.join(&b':'));
        replace(&mut out, "PATH", joined);
    }
    for name in NAMES {
        if name != "PATH"
            && let Some(found) = probed.get(name)
            && !has(&out, name)
        {
            out.push((name.into(), found.clone()));
        }
    }
    if !has(&out, "SHELL") {
        out.push(("SHELL".into(), shell.into()));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::Command;

    use super::*;

    fn env(entries: &[&str]) -> Env {
        entries
            .iter()
            .map(|entry| {
                let (key, value) = entry.split_once('=').expect("key=value");
                (key.into(), value.into())
            })
            .collect()
    }

    #[test]
    fn user_env_merge() {
        // Name, base, probed, want.
        type Case = (
            &'static str,
            &'static [&'static str],
            &'static [&'static str],
            &'static [&'static str],
        );
        let cases: [Case; 4] = [
            (
                "login PATH first, base appended without duplicates, empties dropped",
                &[
                    "PATH=/usr/bin::/opt/kira/bin:/b",
                    "SHELL=/bin/zsh",
                    "HOME=/h",
                ],
                &["PATH=/a::/usr/bin:/b"],
                &[
                    "SHELL=/bin/zsh",
                    "HOME=/h",
                    "PATH=/a:/usr/bin:/b:/opt/kira/bin",
                ],
            ),
            (
                "base names win, probed fills a missing name",
                &["KUBECONFIG=/base/kube", "GOPATH=/base/go", "SHELL=/bin/zsh"],
                &[
                    "KUBECONFIG=/login/kube",
                    "GOPATH=/login/go",
                    "BUN_INSTALL=/login/bun",
                ],
                &[
                    "KUBECONFIG=/base/kube",
                    "GOPATH=/base/go",
                    "SHELL=/bin/zsh",
                    "BUN_INSTALL=/login/bun",
                ],
            ),
            (
                "SHELL filled only when absent",
                &["HOME=/h"],
                &[],
                &["HOME=/h", "SHELL=/fill"],
            ),
            (
                "failed probe keeps base plus SHELL",
                &["PATH=/usr/bin", "GIT_DIR=/x"],
                &[],
                &["PATH=/usr/bin", "GIT_DIR=/x", "SHELL=/fill"],
            ),
        ];
        for (name, base, probed, want) in cases {
            let probed = env(probed)
                .into_iter()
                .map(|(key, value)| (key.to_string_lossy().into_owned(), value))
                .collect();
            let got = merge(&env(base), &probed, Path::new("/fill"));
            assert_eq!(got, env(want), "{name}");
        }
    }

    fn script(path: &Path, text: &str) {
        fs::write(path, text).expect("write script");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("mode");
    }

    fn path_of(env: &Env) -> String {
        env_value(env, "PATH")
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    #[tokio::test]
    async fn user_env_probe() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tools = dir.path().join("tools");
        fs::create_dir(&tools).expect("tools");
        let fake = dir.path().join("fakesh");
        script(
            &fake,
            &format!(
                "#!/bin/sh\necho rc noise\nPATH=\"{}:$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n",
                tools.display()
            ),
        );
        let base = env(&[
            "PATH=/usr/bin:/bin",
            &format!("SHELL={}", fake.display()),
            &format!("HOME={}", dir.path().display()),
        ]);
        let user = UserEnv::new(base.clone(), true, CancellationToken::new());
        assert_eq!(user.current(), base);
        let first = format!("{}:", tools.display());
        assert!(path_of(&user.env().await).starts_with(&first));
        assert!(path_of(&user.current()).starts_with(&first));
    }

    #[tokio::test]
    async fn a_fish_login_shell_is_probed_through_sh() {
        let dir = tempfile::tempdir().expect("temp dir");
        let fish = dir.path().join("fish");
        // Refuses a script of its own, as fish refuses `${NAME+x}`.
        script(
            &fish,
            "#!/bin/sh\ncase \"$4\" in 'exec /bin/sh -c '*) GOPATH=/from/fish; export GOPATH; \
             exec /bin/sh -c \"$4\";; *) exit 1;; esac\n",
        );
        let cancel = CancellationToken::new();
        let base = env(&["PATH=/usr/bin:/bin"]);
        let got = probe_shell(&cancel, &fish, &base, None, &["GOPATH"])
            .await
            .expect("probes");
        assert_eq!(
            got.get("GOPATH").map(OsString::as_os_str),
            Some("/from/fish".as_ref())
        );
    }

    /// A login shell whose first start says so on `ready` and then hangs.
    fn hanging_shell(dir: &Path) -> (PathBuf, Env) {
        let ready = dir.join("ready");
        let made = Command::new("mkfifo").arg(&ready).status().expect("mkfifo");
        assert!(made.success());
        let fake = dir.join("fakesh");
        script(
            &fake,
            &format!(
                "#!/bin/sh\nif [ ! -e '{dir}/ran' ]; then : > '{dir}/ran'; echo up > '{dir}/ready'; \
                 exec sleep 30; fi\nexport GOPATH=/probed\nexec /bin/sh -c \"$4\"\n",
                dir = dir.display()
            ),
        );
        let base = env(&["PATH=/usr/bin:/bin", &format!("SHELL={}", fake.display())]);
        (ready, base)
    }

    async fn started(ready: PathBuf) {
        tokio::task::spawn_blocking(move || {
            let mut line = String::new();
            BufReader::new(fs::File::open(ready).expect("open fifo"))
                .read_line(&mut line)
                .expect("ready line");
        })
        .await
        .expect("reader");
    }

    #[tokio::test]
    async fn a_dropped_first_waiter_hands_the_probe_on() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (ready, base) = hanging_shell(dir.path());
        let user = UserEnv::new(base, true, CancellationToken::new());
        tokio::select! {
            env = user.env() => panic!("ended: {env:?}"),
            () = started(ready) => {}
        }
        let env = user.env().await;
        assert_eq!(env_value(&env, "GOPATH"), Some(OsStr::new("/probed")));
    }

    #[tokio::test]
    async fn a_stop_answers_the_base() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (ready, base) = hanging_shell(dir.path());
        let stop = CancellationToken::new();
        let user = UserEnv::new(base.clone(), true, stop.clone());
        let (env, ()) = tokio::join!(user.env(), async {
            started(ready).await;
            stop.cancel();
        });
        assert_eq!(env, base);
        assert_eq!(user.env().await, base);
        assert_eq!(user.current(), base);
    }
}
