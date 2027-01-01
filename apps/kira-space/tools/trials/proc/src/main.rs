//! `trial-shell` times the login shell question the app will ask, with the user's own shell, and
//! prints variable names only, never values. `Kira Trial.app` starts it for its button "Shell".

use std::process::ExitCode;
use std::time::Instant;

use kira_process::user_env::probe_env;
use tokio_util::sync::CancellationToken;

/// Some of the names the product probe reads, enough to see that the profile was read.
const NAMES: [&str; 8] = [
    "PATH",
    "HOMEBREW_PREFIX",
    "NVM_DIR",
    "VOLTA_HOME",
    "BUN_INSTALL",
    "GOPATH",
    "CARGO_HOME",
    "JAVA_HOME",
];

#[tokio::main]
async fn main() -> ExitCode {
    let at = Instant::now();
    match probe_env(&CancellationToken::new(), &NAMES).await {
        Ok(found) => {
            println!("answered in {} ms", at.elapsed().as_millis());
            let mut names: Vec<&String> = found.keys().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{e}");
            ExitCode::FAILURE
        }
    }
}
