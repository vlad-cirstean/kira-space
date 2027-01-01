//! The spawn seam of `az`.

use std::path::Path;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::probe::{Fault, Output, step};
use kira_process::run::{Env, own_env};
use kira_process::tool::{ToolError, run_io};
use tokio_util::sync::CancellationToken;

/// Appended to the caller's environment (`az` needs HOME and its keyring): no extension prompt,
/// colour or survey; errors only, JSON output.
const HYGIENE: [(&str, &str); 5] = [
    ("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no"),
    ("AZURE_CORE_ONLY_SHOW_ERRORS", "true"),
    ("AZURE_CORE_NO_COLOR", "true"),
    ("AZURE_CORE_SURVEY_MESSAGE", "false"),
    ("AZURE_CORE_OUTPUT", "json"),
];

/// A non-zero exit is an [`Output`] with its code, not an error.
pub trait Runner: Send + Sync {
    fn run<'a>(
        &'a self,
        cancel: CancellationToken,
        path: &'a Path,
        args: &'a [String],
    ) -> BoxFuture<'a, Result<Output, ToolError>>;
}

#[derive(Default)]
pub struct ExecRunner;

impl Runner for ExecRunner {
    fn run<'a>(
        &'a self,
        cancel: CancellationToken,
        path: &'a Path,
        args: &'a [String],
    ) -> BoxFuture<'a, Result<Output, ToolError>> {
        Box::pin(async move {
            let mut env: Env = own_env();
            env.extend(HYGIENE.map(|(name, value)| (name.into(), value.into())));
            let out = run_io(&cancel, path, args, None, Some(&env), &[]).await;
            match out.result {
                Ok(()) => Ok(Output {
                    stdout: out.stdout,
                    ..Output::default()
                }),
                Err(ToolError::Exit { code, stderr }) => Ok(Output {
                    stdout: out.stdout,
                    stderr: stderr.into_bytes(),
                    exit_code: code,
                }),
                Err(error) => Err(error),
            }
        })
    }
}

/// Why `az` gave no output to read.
#[derive(Debug)]
pub(super) enum Failed {
    Timeout(Duration),
    Cancelled,
    Exit { code: i32, stderr: String },
    TooLarge,
    Start(String),
}

/// One `az` run under its own deadline; an expired one is not the caller's cancel.
pub(super) async fn run_within(
    runner: &dyn Runner,
    cancel: &CancellationToken,
    path: &Path,
    limit: Duration,
    args: &[String],
) -> Result<Vec<u8>, Failed> {
    let (out, fault) = step(cancel, limit, |token| runner.run(token, path, args)).await;
    match fault {
        None => Ok(out.stdout),
        Some(Fault::Timeout) => Err(Failed::Timeout(limit)),
        Some(Fault::Cancelled) => Err(Failed::Cancelled),
        Some(Fault::Exit) => Err(Failed::Exit {
            code: out.exit_code,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }),
        Some(Fault::Start(ToolError::TooLarge)) => Err(Failed::TooLarge),
        Some(Fault::Start(error)) => Err(Failed::Start(error.to_string())),
    }
}
