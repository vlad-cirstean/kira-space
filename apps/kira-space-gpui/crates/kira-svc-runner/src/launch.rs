//! The spawn of a session from arguments and an environment the caller made.

use std::collections::HashMap;
use std::ffi::OsString;

use kira_process::run::Env;
use kira_runner_proto::message::{
    MODE_PIPE, MODE_PTY, SpawnSpec, TAG_AGENT, TAG_RUN, TAG_SCRIPT, Tag,
};

use crate::redraw::Size;

/// The shell of a session in a host that names none.
pub const HOST_SHELL: &str = "/bin/sh";

/// `NAME=value` entries. No `Debug`: they can carry a secret.
#[derive(Clone)]
pub enum Environment {
    /// The whole environment of a child on this machine.
    Local(Vec<String>),
    /// The session's own variables, added to a host's base. This machine's environment never
    /// goes to a host.
    Host(Vec<String>),
}

impl Environment {
    fn apply(self, spec: &mut SpawnSpec) {
        match self {
            Self::Local(env) => spec.env = env,
            Self::Host(env) => spec.add_env = env,
        }
    }
}

/// What a terminal is for.
#[derive(Clone, Copy, Debug)]
pub enum Work<'a> {
    Agent { provider: &'a str },
    Script { run: &'a str },
}

impl Work<'_> {
    pub fn tag(self, terminal: &str) -> Tag {
        let (kind, owner, title) = match self {
            Self::Agent { provider } => (TAG_AGENT, terminal, provider),
            Self::Script { run } => (TAG_SCRIPT, run, ""),
        };
        Tag {
            kind: kind.to_owned(),
            owner: owner.to_owned(),
            title: title.to_owned(),
        }
    }
}

/// No `Debug`: `argv` can carry a secret.
pub struct Terminal<'a> {
    pub session: &'a str,
    pub dir: &'a str,
    pub size: Size,
    pub argv: Vec<String>,
    pub env: Environment,
}

pub fn terminal(launch: Terminal<'_>, work: Work<'_>) -> SpawnSpec {
    let mut spec = SpawnSpec {
        session: launch.session.to_owned(),
        mode: MODE_PTY.to_owned(),
        argv: launch.argv,
        dir: launch.dir.to_owned(),
        cols: launch.size.cols,
        rows: launch.size.rows,
        tag: work.tag(launch.session),
        ..SpawnSpec::default()
    };
    launch.env.apply(&mut spec);
    spec
}

/// A headless run that ADE or a background script owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Run,
    /// Tagged as a script, so the reattach of ADE runs never sees it.
    Script,
}

impl RunKind {
    pub fn tag(self, run: &str) -> Tag {
        let kind = match self {
            Self::Run => TAG_RUN,
            Self::Script => TAG_SCRIPT,
        };
        Tag {
            kind: kind.to_owned(),
            owner: run.to_owned(),
            ..Tag::default()
        }
    }
}

/// A pipe session whose prompt is its whole stdin.
pub fn pipe(
    run: &str,
    kind: RunKind,
    argv: Vec<String>,
    env: Environment,
    dir: String,
    prompt: Vec<u8>,
) -> SpawnSpec {
    let mut spec = SpawnSpec {
        session: run.to_owned(),
        mode: MODE_PIPE.to_owned(),
        argv,
        dir,
        stdin: prompt,
        close_stdin: true,
        tag: kind.tag(run),
        ..SpawnSpec::default()
    };
    env.apply(&mut spec);
    spec
}

/// The command line names this machine's shell: a host runs its own.
pub fn host_argv(mut argv: Vec<String>, shell: &str) -> Vec<String> {
    if let Some(program) = argv.first_mut() {
        let shell = if shell.is_empty() { HOST_SHELL } else { shell };
        shell.clone_into(program);
    }
    argv
}

/// What of a child's environment may go to a host: every entry but this machine's own. Each
/// entry of `desktop` takes one equal entry of `child`, so a variable the caller set again with
/// the same value still goes.
pub fn host_env(child: Env, desktop: &Env) -> Env {
    let mut own: HashMap<&(OsString, OsString), usize> = HashMap::new();
    for entry in desktop {
        *own.entry(entry).or_default() += 1;
    }
    child
        .into_iter()
        .filter(|entry| match own.get_mut(entry) {
            Some(left) if *left > 0 => {
                *left -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_machines_environment_stays_here() {
        let env = |entries: &[(&str, &str)]| -> Env {
            entries
                .iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect()
        };
        let desktop = env(&[("HOME", "/Users/u"), ("TOOL_TIMEOUT", "1")]);
        let child = env(&[
            ("HOME", "/Users/u"),
            ("TOOL_TIMEOUT", "1"),
            ("RUN", "7"),
            ("TOOL_TIMEOUT", "1"),
        ]);
        assert_eq!(
            host_env(child, &desktop),
            env(&[("RUN", "7"), ("TOOL_TIMEOUT", "1")])
        );
    }
}
