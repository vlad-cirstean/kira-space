//! The two release tools of the release workflows.
//!
//!     gh api --paginate --slurp "repos/$GH_REPO/releases?per_page=100" |
//!       cargo run --locked -p kira-release -- index -asset NAME [-publish TAG]
//!     cargo run --locked -p kira-release -- retention -releases F -latest TAG \
//!       [-asset NAME] [-deletes F]

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::ExitCode;

use kira_release::consts::MAC_ASSET;
use kira_release::{decode_releases, index, retention};

/// One subcommand; `name` prefixes its errors.
struct Tool {
    name: &'static str,
    flags: &'static [&'static str],
    run: fn(Flags) -> Result<(), String>,
}

const INDEX: Tool = Tool {
    name: "releaseindex",
    flags: &["asset", "publish"],
    run: run_index,
};
const RETENTION: Tool = Tool {
    name: "releaseretention",
    flags: &["releases", "latest", "asset", "deletes"],
    run: run_retention,
};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let tool = match args.next().as_deref() {
        Some("index") => INDEX,
        Some("retention") => RETENTION,
        _ => return fail(2, "usage: kira-release index|retention [flags]"),
    };
    let flags = match parse_flags(args, tool.flags) {
        Ok(flags) => flags,
        Err(message) => return fail(2, &format!("{}: {message}", tool.name)),
    };
    match (tool.run)(flags) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(1, &format!("{}: {message}", tool.name)),
    }
}

fn fail(code: u8, message: &str) -> ExitCode {
    // Nowhere left to report a failed write to stderr.
    let _ignored = writeln!(std::io::stderr(), "{message}");
    ExitCode::from(code)
}

type Flags = HashMap<String, String>;

/// `-name value`, `--name value` and `-name=value`, as the workflows write them.
fn parse_flags(mut args: impl Iterator<Item = String>, known: &[&str]) -> Result<Flags, String> {
    let mut flags = Flags::new();
    while let Some(arg) = args.next() {
        let Some(flag) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) else {
            return Err(format!("unexpected argument {arg:?}"));
        };
        let (name, value) = match flag.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (flag.to_owned(), args.next()),
        };
        if !known.contains(&name.as_str()) {
            return Err(format!("flag provided but not defined: -{name}"));
        }
        let value = value.ok_or_else(|| format!("flag needs an argument: -{name}"))?;
        flags.insert(name, value);
    }
    Ok(flags)
}

fn write_out(text: &str) -> Result<(), String> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .map_err(|e| e.to_string())
}

fn run_index(mut flags: Flags) -> Result<(), String> {
    let asset = flags.remove("asset").unwrap_or_default();
    let publish = flags.remove("publish").unwrap_or_default();
    if asset.is_empty() {
        return Err("-asset is required".into());
    }
    let mut data = Vec::new();
    std::io::stdin()
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    let releases = decode_releases(&data)?;
    write_out(&index::format_index(&releases, &asset, &publish)?)
}

fn run_retention(mut flags: Flags) -> Result<(), String> {
    let path = flags.remove("releases").unwrap_or_default();
    let latest = flags.remove("latest").unwrap_or_default();
    let asset = flags
        .remove("asset")
        .unwrap_or_else(|| MAC_ASSET.to_owned());
    if path.is_empty() || latest.is_empty() {
        return Err("-releases and -latest are required".into());
    }
    let data = std::fs::read(&path).map_err(|e| format!("open {path}: {e}"))?;
    let plan = retention::plan(&decode_releases(&data)?, &latest, &asset)?;
    write_out(&plan.report())?;
    match flags.remove("deletes").filter(|p| !p.is_empty()) {
        Some(out) => {
            std::fs::write(&out, plan.deletes_file()).map_err(|e| format!("write {out}: {e}"))
        }
        None => Ok(()),
    }
}
