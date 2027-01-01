//! The user's shell, the argv that runs one script text through it, and the environment a child
//! must not inherit.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use crate::run::Env;

/// The fallback when `$SHELL` is unset, not absolute or not executable; never given `-l`.
pub const DEFAULT_SHELL: &str = "/bin/sh";

const GIT_ENV_KEYS: [&str; 18] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_NAMESPACE",
    "GIT_SSH_COMMAND",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "SSH_ASKPASS_REQUIRE",
    "KIRA_ASKPASS_SOCK",
    "KIRA_ASKPASS_TOKEN",
];
/// Git's indexed injected-config variables.
const GIT_ENV_PREFIXES: [&str; 2] = ["GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_"];

/// An absolute, executable `$SHELL` with the login flag, else [`DEFAULT_SHELL`] without it. A
/// login shell resolves npm and Homebrew.
pub fn resolve(shell: Option<&OsStr>, is_executable: impl Fn(&Path) -> bool) -> (PathBuf, bool) {
    let shell = shell.map(Path::new);
    match shell {
        Some(shell) if shell.is_absolute() && is_executable(shell) => (shell.to_path_buf(), true),
        _ => (PathBuf::from(DEFAULT_SHELL), false),
    }
}

/// `script` travels as one element, never joined into a string.
pub fn argv(shell: &Path, login: bool, script: &str) -> Vec<OsString> {
    let flags: &[&str] = if login { &["-l", "-c"] } else { &["-c"] };
    std::iter::once(shell.as_os_str().to_os_string())
        .chain(flags.iter().map(OsString::from))
        .chain([OsString::from(script)])
        .collect()
}

/// `shell -l -i`, running `script` when there is one: the shell as the user's own terminal starts
/// it. Start it in a session of its own, or it takes the caller's terminal.
pub fn interactive_argv(shell: &Path, script: Option<&str>) -> Vec<OsString> {
    let mut words: Vec<OsString> = vec![shell.into(), "-l".into(), "-i".into()];
    if let Some(script) = script {
        words.extend(["-c".into(), script.into()]);
    }
    words
}

/// `text` as one word that bash, zsh, sh and fish read alike. Inside single quotes fish treats a
/// backslash as an escape, POSIX shells do not, so each quote and backslash leaves the quoting and
/// is written escaped.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        match c {
            '\'' => out.push_str(r"'\''"),
            '\\' => out.push_str(r"'\\'"),
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// `env` without the git and askpass variables that would mis-target or hijack a child's git
/// calls.
pub fn scrub_git_env(mut env: Env) -> Env {
    env.retain(|(name, _)| {
        !GIT_ENV_KEYS.iter().any(|key| name == key)
            && !GIT_ENV_PREFIXES
                .iter()
                .any(|prefix| name.as_bytes().starts_with(prefix.as_bytes()))
    });
    env
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn strings(argv: Vec<OsString>) -> Vec<String> {
        argv.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn argv_golden() {
        let script = "echo \"hi $HOME\" && npm ci; printf 'a\\nb\\tc' | grep -F 'x`y'";
        assert_eq!(
            strings(argv(Path::new("/usr/local/bin/zsh"), true, script)),
            ["/usr/local/bin/zsh", "-l", "-c", script]
        );
        assert_eq!(
            strings(argv(Path::new(DEFAULT_SHELL), false, script)),
            ["/bin/sh", "-c", script]
        );
    }

    #[test]
    fn empty_script_is_still_one_element() {
        assert_eq!(
            strings(argv(Path::new(DEFAULT_SHELL), false, "")),
            ["/bin/sh", "-c", ""]
        );
    }

    #[test]
    fn login_shell_when_absolute_and_executable() {
        let fish = "/opt/homebrew/bin/fish";
        let got = resolve(Some(OsStr::new(fish)), |path| path == Path::new(fish));
        assert_eq!(got, (PathBuf::from(fish), true));
    }

    #[test]
    fn falls_back_when_unset() {
        assert_eq!(
            resolve(None, |_| true),
            (PathBuf::from(DEFAULT_SHELL), false)
        );
    }

    #[test]
    fn falls_back_when_relative() {
        let got = resolve(Some(OsStr::new("bash")), |_| true);
        assert_eq!(got, (PathBuf::from(DEFAULT_SHELL), false));
    }

    #[test]
    fn falls_back_when_not_executable() {
        let got = resolve(Some(OsStr::new("/bin/bash")), |_| false);
        assert_eq!(got, (PathBuf::from(DEFAULT_SHELL), false));
    }

    /// Runs every installed shell: fish reads a backslash inside single quotes as an escape,
    /// which once let `x\';cmd;#` break out of a launch message.
    #[test]
    fn quote_round_trip() {
        let cases = [
            "",
            "plain",
            "has space",
            "it's a test",
            "''double single''",
            "back\\slash",
            r"x\';touch PWNED;#",
            "trail\\",
            r"\\'\",
            "dollar $HOME sign",
            "line1\nline2",
            "trailing'",
            "'leading",
        ];
        let mut ran = 0;
        for shell in ["sh", "bash", "zsh", "fish"] {
            let path = std::env::var_os("PATH");
            let Some(shell) = crate::locate::look_path(shell, path.as_deref()) else {
                continue;
            };
            ran += 1;
            for case in cases {
                let quoted = quote(case);
                let dir = tempfile::tempdir().expect("temp dir");
                let out = Command::new(&shell)
                    .arg("-c")
                    .arg(format!("printf %s {quoted}"))
                    .current_dir(dir.path())
                    .output()
                    .expect("shell runs");
                assert!(out.status.success(), "{shell:?}: {quoted}");
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout),
                    case,
                    "{shell:?}: {quoted}"
                );
                let left = std::fs::read_dir(dir.path()).expect("read dir").count();
                assert_eq!(left, 0, "{shell:?}: {quoted} ran a command");
            }
        }
        assert!(ran > 0, "no shell found");
    }
}
