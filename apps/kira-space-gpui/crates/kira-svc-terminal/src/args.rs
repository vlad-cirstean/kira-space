//! What `Open` takes and what it refuses.

use std::path::Path;

use kira_base::ids::is_client_id;
use kira_wire::terminal::OpenArgs;

use crate::backend::Size;

const MAX_DIM: i64 = 1000;
/// Under the argument limit of macOS, so a long command is named instead of failing to start.
const MAX_COMMAND: usize = 64 * 1024;
const MAX_TOKEN: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Shell,
    Agent,
    Script,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Launch {
    pub kind: Kind,
    pub size: Size,
}

/// In the order they are checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoTerminalId,
    TerminalIdForm,
    NoWindowKey,
    Size,
    LaunchKind,
    ScriptToken,
    AgentToken,
    ScriptIdKind,
    CwdRelative,
    CwdMissing,
    CommandTooLong,
}

/// `remote`: the launch's folder is in a host, so it is not looked up here. With a script id the
/// stored script gives folder and command, and those of `args` are not checked. The folder check
/// is no trust boundary: it names a stale path instead of failing to start.
pub fn check(
    args: &OpenArgs,
    remote: bool,
    is_dir: impl Fn(&Path) -> bool,
) -> Result<Launch, Refusal> {
    if args.terminal_id.is_empty() {
        return Err(Refusal::NoTerminalId);
    }
    if !is_client_id(&args.terminal_id) {
        return Err(Refusal::TerminalIdForm);
    }
    if args.window_key.is_empty() {
        return Err(Refusal::NoWindowKey);
    }
    let size = size(args.cols, args.rows)?;
    let kind = match args.launch_kind.as_str() {
        "" | "shell" => Kind::Shell,
        "agent" => Kind::Agent,
        "script" => Kind::Script,
        _ => return Err(Refusal::LaunchKind),
    };
    let token = &args.script_launch_token;
    if !token.is_empty() && (args.script_id.is_empty() || token.len() > MAX_TOKEN) {
        return Err(Refusal::ScriptToken);
    }
    let token = &args.agent_launch_token;
    if !token.is_empty() && (kind != Kind::Agent || token.len() > MAX_TOKEN) {
        return Err(Refusal::AgentToken);
    }
    let launch = Launch { kind, size };
    if !args.script_id.is_empty() {
        return match kind {
            Kind::Script => Ok(launch),
            Kind::Shell | Kind::Agent => Err(Refusal::ScriptIdKind),
        };
    }
    let cwd = Path::new(&args.cwd);
    if !cwd.is_absolute() {
        return Err(Refusal::CwdRelative);
    }
    if !remote && !is_dir(cwd) {
        return Err(Refusal::CwdMissing);
    }
    if too_long(&args.command) {
        return Err(Refusal::CommandTooLong);
    }
    Ok(launch)
}

/// A terminal's size, each side 1 to 1000.
pub fn size(cols: i64, rows: i64) -> Result<Size, Refusal> {
    Ok(Size {
        cols: dimension(cols)?,
        rows: dimension(rows)?,
    })
}

/// Also for a command that was changed after [`check`].
pub fn too_long(command: &str) -> bool {
    command.len() > MAX_COMMAND
}

fn dimension(value: i64) -> Result<u16, Refusal> {
    u16::try_from(value)
        .ok()
        .filter(|&value| (1..=MAX_DIM).contains(&i64::from(value)))
        .ok_or(Refusal::Size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_refusal_wins_and_a_script_id_ends_the_checks() {
        let mut args = OpenArgs {
            terminal_id: "t1".to_owned(),
            window_key: "w".to_owned(),
            cols: 0,
            rows: 24,
            launch_kind: "nothing".to_owned(),
            ..OpenArgs::default()
        };
        let refusal = |args: &OpenArgs| check(args, false, |_| false).map(|launch| launch.kind);
        assert_eq!(refusal(&args), Err(Refusal::Size));
        args.cols = 80;
        assert_eq!(refusal(&args), Err(Refusal::LaunchKind));
        args.launch_kind = "agent".to_owned();
        args.script_id = "s".to_owned();
        assert_eq!(refusal(&args), Err(Refusal::ScriptIdKind));
        args.launch_kind = "script".to_owned();
        assert_eq!(refusal(&args), Ok(Kind::Script));
        args.script_id.clear();
        args.cwd = "/gone".to_owned();
        assert_eq!(refusal(&args), Err(Refusal::CwdMissing));
        assert!(check(&args, true, |_| false).is_ok());
    }
}
