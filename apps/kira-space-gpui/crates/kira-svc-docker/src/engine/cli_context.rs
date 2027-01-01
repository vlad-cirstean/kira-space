//! Asks the docker CLI for its context rather than reading its config file, which can hold
//! registry logins.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use kira_base::sync::unpoisoned;
use kira_process::locate::locate;
use kira_process::tool::run_io;
use tokio_util::sync::CancellationToken;

use super::endpoint::Env;

const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct CliContext {
    known: Mutex<Option<String>>,
}

impl CliContext {
    /// The CLI's current context, "" when unknown. A start failure or time-out is not kept.
    pub async fn name(&self, env: &Env) -> String {
        if let Some(known) = unpoisoned(self.known.lock()).clone() {
            return known;
        }
        match query(env).await {
            Some(name) => {
                *unpoisoned(self.known.lock()) = Some(name.clone());
                name
            }
            None => String::new(),
        }
    }

    pub fn forget(&self) {
        *unpoisoned(self.known.lock()) = None;
    }
}

/// `None` when there is no definite answer.
async fn query(env: &Env) -> Option<String> {
    let path = env.var("PATH");
    let path = path.as_deref().map(OsStr::new);
    let Some(program) = locate("docker", path, &env.docker_places).path else {
        return Some(String::new());
    };
    // `context show` needs docker CLI 23.0; older ones answer `context ls`.
    let output = match run(env, &program, &["context", "show"]).await {
        Some(output) => output,
        None => {
            let format = "{{if .Current}}{{.Name}}{{end}}";
            run(env, &program, &["context", "ls", "--format", format]).await?
        }
    };
    let words: Vec<&str> = output.split_whitespace().collect();
    Some(match words.as_slice() {
        [name] => (*name).to_owned(),
        _ => String::new(),
    })
}

async fn run(env: &Env, program: &Path, args: &[&str]) -> Option<String> {
    let cancel = CancellationToken::new();
    let child_env = env.child_env();
    let mut running = std::pin::pin!(run_io(&cancel, program, args, None, Some(&child_env), &[]));
    let output = tokio::select! {
        output = &mut running => output,
        () = tokio::time::sleep(TIMEOUT) => {
            cancel.cancel();
            running.await;
            return None;
        }
    };
    output.result.ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}
