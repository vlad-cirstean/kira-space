//! The command line. Flags take Go's forms too, since container files of older hosts use them:
//! `--flag value`, `--flag=value` and the same with one dash.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_runner_client::release;
use semver::Version;

use crate::USAGE;

const GRACE: Duration = Duration::from_secs(3);
const BRIDGE_USAGE: &str = "usage: kira-runner pack-bridge <service> desktop:<repoId>";
const GITBRIDGE_USAGE: &str = "usage: kira-runner gitbridge <host> <service> <repo>";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// A command line no command takes, with what to print.
    Usage(&'static str),
    Version,
    Daemon {
        state: PathBuf,
        idle: Option<Duration>,
    },
    Stdio {
        state: Option<PathBuf>,
    },
    Idle,
    List {
        home: Option<PathBuf>,
    },
    Stop {
        home: Option<PathBuf>,
        grace: Duration,
        /// Stop only the daemons of older releases.
        below: Option<Below>,
    },
    PackBridge {
        service: String,
        repo: String,
    },
    GitBridge {
        host: String,
        service: String,
        repo: String,
    },
    KiraGit(Vec<String>),
}

/// `stop --below`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Below {
    pub(crate) version: Version,
    /// Holds `<version>/kira-runner` where programs and state lie apart, as in a host container.
    pub(crate) programs: Option<PathBuf>,
}

/// `args` with argument zero, which selects the git helper when it is named `kira-git`.
pub(crate) fn parse(mut args: Vec<OsString>) -> Command {
    if args.is_empty() {
        return Command::Usage(USAGE);
    }
    let zero = args.remove(0);
    let text = |args: Vec<OsString>| {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    };
    if Path::new(&zero).file_name() == Some(OsStr::new("kira-git")) {
        return Command::KiraGit(text(args));
    }
    if args.is_empty() {
        return Command::Usage(USAGE);
    }
    let command = args.remove(0);
    let parsed = match command.to_str() {
        Some("daemon") => daemon(args),
        Some("--stdio") => flags(args, &["state"]).map(|mut found| Command::Stdio {
            state: found.path("state"),
        }),
        Some("idle") => Some(Command::Idle),
        Some("list") => list(args),
        Some("stop") => stop(args),
        Some("pack-bridge") => return pack_bridge(args),
        Some("gitbridge") => return git_bridge(args),
        Some("kira-git") => Some(Command::KiraGit(text(args))),
        Some("version") => Some(Command::Version),
        _ => None,
    };
    parsed.unwrap_or(Command::Usage(USAGE))
}

fn daemon(args: Vec<OsString>) -> Option<Command> {
    let mut found = flags(args, &["state", "idle"])?;
    let idle = match found.take("idle") {
        Some(value) => Some(duration(&value)?),
        None => None,
    };
    let state = found.path("state")?;
    Some(Command::Daemon {
        state,
        // Zero keeps the default.
        idle: idle.filter(|idle| !idle.is_zero()),
    })
}

fn list(args: Vec<OsString>) -> Option<Command> {
    // `--grace` is taken and not used, as one flag set serves both commands.
    let mut found = flags(args, &["home", "grace"])?;
    if found.rest {
        return None;
    }
    if let Some(value) = found.take("grace") {
        duration(&value)?;
    }
    Some(Command::List {
        home: found.path("home"),
    })
}

fn stop(args: Vec<OsString>) -> Option<Command> {
    let mut found = flags(args, &["home", "grace", "below", "programs"])?;
    if found.rest {
        return None;
    }
    let grace = match found.take("grace") {
        Some(value) => duration(&value)?,
        None => GRACE,
    };
    let version = match found.take("below") {
        Some(value) => Some(release(value.to_str()?)?),
        None => None,
    };
    let programs = found.path("programs");
    let below = match version {
        Some(version) => Some(Below { version, programs }),
        // A program folder is read only to check an older daemon's process.
        None if programs.is_some() => return None,
        None => None,
    };
    Some(Command::Stop {
        home: found.path("home"),
        grace,
        below,
    })
}

fn git_bridge(args: Vec<OsString>) -> Command {
    let text: Option<Vec<String>> = args.into_iter().map(|arg| arg.into_string().ok()).collect();
    match text.map(<[String; 3]>::try_from) {
        Some(Ok([host, service, repo])) => Command::GitBridge {
            host,
            service,
            repo,
        },
        _ => Command::Usage(GITBRIDGE_USAGE),
    }
}

fn pack_bridge(args: Vec<OsString>) -> Command {
    let text: Option<Vec<&str>> = args.iter().map(|arg| arg.to_str()).collect();
    match text.as_deref() {
        Some([service, repo]) => match repo.strip_prefix("desktop:") {
            Some(repo) => Command::PackBridge {
                service: (*service).to_owned(),
                repo: repo.to_owned(),
            },
            None => Command::Usage(BRIDGE_USAGE),
        },
        _ => Command::Usage(BRIDGE_USAGE),
    }
}

/// As Go reads a duration: `300ms`, `72h0m0s`, or a bare `0`.
fn duration(value: &OsStr) -> Option<Duration> {
    let text = value.to_str()?;
    if text == "0" {
        return Some(Duration::ZERO);
    }
    let parsed: jiff::SignedDuration = text.parse().ok()?;
    Duration::try_from(parsed).ok()
}

/// The values of the flags given, the last one of a name.
struct Found {
    values: Vec<(&'static str, OsString)>,
    /// Arguments followed the flags.
    rest: bool,
}

impl Found {
    fn take(&mut self, name: &str) -> Option<OsString> {
        let at = self.values.iter().rposition(|(found, _)| *found == name)?;
        Some(self.values.swap_remove(at).1)
    }

    /// An empty value is no value.
    fn path(&mut self, name: &str) -> Option<PathBuf> {
        self.take(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }
}

/// Reads the flags of `known`, which all take a value, up to the first other argument. `None` for
/// an unknown flag or a missing value.
fn flags(args: Vec<OsString>, known: &[&'static str]) -> Option<Found> {
    let mut parser = lexopt::Parser::from_args(two_dashes(args, known));
    let mut found = Found {
        values: Vec::new(),
        rest: false,
    };
    while let Some(argument) = parser.next().ok()? {
        match argument {
            lexopt::Arg::Long(long) => {
                let name = known.iter().find(|name| **name == long)?;
                found.values.push((name, parser.value().ok()?));
            }
            lexopt::Arg::Value(_) => {
                found.rest = true;
                break;
            }
            lexopt::Arg::Short(_) => return None,
        }
    }
    Some(found)
}

/// Spells `-flag` of a known flag as `--flag`, which `lexopt` would read as short flags. The value
/// after a flag is left as it is.
fn two_dashes(args: Vec<OsString>, known: &[&str]) -> Vec<OsString> {
    let mut value_next = false;
    let mut flags_ended = false;
    args.into_iter()
        .map(|arg| {
            if std::mem::take(&mut value_next) || flags_ended {
                return arg;
            }
            let Some(text) = arg.to_str() else {
                return arg;
            };
            let Some(dashed) = text.strip_prefix('-').filter(|rest| !rest.is_empty()) else {
                flags_ended = true;
                return arg;
            };
            let bare = dashed.strip_prefix('-').unwrap_or(dashed);
            let name = bare.split('=').next().unwrap_or(bare);
            if !known.contains(&name) {
                flags_ended = dashed == "-";
                return arg;
            }
            value_next = !bare.contains('=');
            format!("--{bare}").into()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: &str) -> Command {
        parse(args.split(' ').map(OsString::from).collect())
    }

    #[test]
    fn every_form_of_a_command_line() {
        let state = || PathBuf::from("/s");
        let daemon = |idle| Command::Daemon {
            state: state(),
            idle,
        };
        let stop = |home: Option<&str>, millis, below: Option<Below>| Command::Stop {
            home: home.map(PathBuf::from),
            grace: Duration::from_millis(millis),
            below,
        };
        let below = |programs: Option<&str>| {
            Some(Below {
                version: Version::new(0, 4, 10),
                programs: programs.map(PathBuf::from),
            })
        };
        let gitbridge_usage = Command::Usage(GITBRIDGE_USAGE);
        let usage = Command::Usage(USAGE);
        let bridge_usage = Command::Usage(BRIDGE_USAGE);
        let git = |args: &[&str]| Command::KiraGit(args.iter().map(|&a| a.to_owned()).collect());
        let cases = [
            ("kira-runner", &usage),
            ("kira-runner nonsense", &usage),
            ("kira-runner daemon", &usage),
            ("kira-runner daemon --state", &usage),
            ("kira-runner daemon --state /s --odd 1", &usage),
            ("kira-runner daemon --state /s --idle soon", &usage),
            ("kira-runner daemon --state /s", &daemon(None)),
            ("kira-runner daemon --state=/s --idle=0", &daemon(None)),
            (
                "kira-runner daemon -state /s -idle 72h0m0s",
                &daemon(Some(Duration::from_secs(72 * 3600))),
            ),
            (
                "kira-runner daemon -state=/s -idle=300ms more",
                &daemon(Some(Duration::from_millis(300))),
            ),
            ("kira-runner --stdio", &Command::Stdio { state: None }),
            (
                "kira-runner --stdio -state /s",
                &Command::Stdio {
                    state: Some(state()),
                },
            ),
            ("kira-runner idle", &Command::Idle),
            ("kira-runner list", &Command::List { home: None }),
            ("kira-runner list extra", &usage),
            ("kira-runner stop", &stop(None, 3000, None)),
            (
                "kira-runner stop -home /h --grace=1s --below 0.4.10",
                &stop(Some("/h"), 1000, below(None)),
            ),
            (
                "kira-runner stop --below=v0.4.10 -programs /p",
                &stop(None, 3000, below(Some("/p"))),
            ),
            ("kira-runner stop --below soon", &usage),
            ("kira-runner stop --programs /p", &usage),
            ("kira-runner stop --keep 0.4.10", &usage),
            (
                "kira-runner gitbridge h1 git-upload-pack /r",
                &Command::GitBridge {
                    host: "h1".to_owned(),
                    service: "git-upload-pack".to_owned(),
                    repo: "/r".to_owned(),
                },
            ),
            ("kira-runner gitbridge h1 git-upload-pack", &gitbridge_usage),
            // A value is taken as it is, whatever it starts with.
            (
                "kira-runner stop --home -home",
                &stop(Some("-home"), 3000, None),
            ),
            (
                "kira-runner pack-bridge git-upload-pack desktop:r1",
                &Command::PackBridge {
                    service: "git-upload-pack".to_owned(),
                    repo: "r1".to_owned(),
                },
            ),
            ("kira-runner pack-bridge git-upload-pack r1", &bridge_usage),
            ("kira-runner kira-git push main", &git(&["push", "main"])),
            ("/opt/kira/bin/kira-git status", &git(&["status"])),
            ("kira-runner version", &Command::Version),
        ];
        for (args, want) in cases {
            assert_eq!(&line(args), want, "{args}");
        }
    }
}
