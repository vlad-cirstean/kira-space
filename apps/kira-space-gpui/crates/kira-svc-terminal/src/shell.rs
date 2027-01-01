//! The shell of a terminal, how it is started and what it finds in its environment. No value of
//! the environment is ever logged.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use kira_process::run::{Env, env_value};
use kira_process::shell::resolve;

/// The app as a terminal program names itself.
#[derive(Clone, Copy, Debug)]
pub struct App<'a> {
    pub name: &'a str,
    pub version: &'a str,
}

/// `$SHELL` when it is an executable absolute path, else the shell of `uid` in `passwd` (the text
/// of `/etc/passwd`), else `/bin/sh`.
pub fn choose(
    shell: Option<&OsStr>,
    passwd: Option<&str>,
    uid: u32,
    is_executable: impl Fn(&Path) -> bool,
) -> PathBuf {
    let (chosen, found) = resolve(shell, &is_executable);
    if found {
        return chosen;
    }
    let listed = passwd.and_then(|text| passwd_shell(text, uid));
    resolve(listed.map(OsStr::new), is_executable).0
}

fn passwd_shell(text: &str, uid: u32) -> Option<&str> {
    let uid = uid.to_string();
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.nth(2)? == uid).then_some(())?;
        fields.nth(3)
    })
}

/// An interactive login shell, running `command` when there is one.
fn argv(shell: &Path, command: &str) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec![shell.into(), "-l".into(), "-i".into()];
    if !command.is_empty() {
        argv.extend(["-c".into(), command.into()]);
    }
    argv
}

/// `own` is this machine's environment, read only for what it already sets.
fn session_env(app: App<'_>, own: &Env) -> Env {
    let mut env: Env = vec![
        ("TERM".into(), "xterm-256color".into()),
        ("COLORTERM".into(), "truecolor".into()),
        ("TERM_PROGRAM".into(), app.name.into()),
        ("TERM_PROGRAM_VERSION".into(), app.version.into()),
    ];
    // Claude Code cannot tell what this terminal reports per wheel step and would scroll 1 row.
    if env_value(own, "CLAUDE_CODE_SCROLL_SPEED").is_none() {
        env.push(("CLAUDE_CODE_SCROLL_SPEED".into(), "3".into()));
    }
    env
}

/// A terminal on this machine: `own`, the session's variables, then the launch's.
pub fn local(
    shell: &Path,
    command: &str,
    mut own: Env,
    app: App<'_>,
    launch: Env,
) -> (Vec<OsString>, Env) {
    let session = session_env(app, &own);
    own.extend(session);
    own.extend(launch);
    (argv(shell, command), own)
}

/// A terminal in a host: `shell` is a path there, and the variables add to the host's own. This
/// machine's environment never goes there.
pub fn host(
    shell: &Path,
    command: &str,
    own: &Env,
    app: App<'_>,
    launch: Env,
) -> (Vec<OsString>, Env) {
    let mut added = session_env(app, own);
    added.extend(launch);
    (argv(shell, command), added)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: App<'_> = App {
        name: "Kira Space",
        version: "1.2.3",
    };

    #[test]
    fn the_passwd_entry_of_the_user_stands_in_for_an_unusable_shell() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nme:x:1000:1000::/home/me:/usr/bin/zsh\n";
        let exists = |path: &Path| path != Path::new("/gone");
        let choose = |shell: &str, uid| choose(Some(OsStr::new(shell)), Some(passwd), uid, exists);
        assert_eq!(choose("/bin/fish", 1000), Path::new("/bin/fish"));
        assert_eq!(choose("/gone", 1000), Path::new("/usr/bin/zsh"));
        assert_eq!(choose("bash", 7), Path::new("/bin/sh"));
    }

    #[test]
    fn this_machines_environment_stays_out_of_a_host() {
        let own: Env = vec![("KIRA_OWN".into(), "1".into())];
        let launch: Env = vec![("KIRA_RUN".into(), "2".into())];
        let shell = Path::new("/bin/sh");
        let (words, env) = local(shell, "ls", own.clone(), APP, launch.clone());
        assert_eq!(words, ["/bin/sh", "-l", "-i", "-c", "ls"]);
        assert!(env_value(&env, "KIRA_OWN").is_some());
        let (words, added) = host(shell, "", &own, APP, launch);
        assert_eq!(words, ["/bin/sh", "-l", "-i"]);
        assert!(env_value(&added, "KIRA_OWN").is_none());
        assert!(env_value(&added, "KIRA_RUN").is_some());
    }
}
