//! What this program does when git runs it as a helper. Nothing is opened and no runtime starts.

use std::ffi::OsString;
use std::process::ExitCode;

/// Runs the helper `args` (the program's whole command line) ask for, if any: `askpass <prompt>`.
/// Every `main` calls it first.
pub fn run_helper(args: impl IntoIterator<Item = OsString>) -> Option<ExitCode> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != "askpass" {
        return None;
    }
    let args: Vec<OsString> = args.collect();
    let code =
        kira_svc_gitcred::run_helper(&args, |name| std::env::var_os(name), &mut std::io::stdout());
    Some(ExitCode::from(code))
}
