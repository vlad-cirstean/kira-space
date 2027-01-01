//! A headless run: its environment, and what its output says.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_files::{Service, TempDir};
use kira_process::lines::LineWriter;
use kira_process::run::Env;

use crate::headless::{
    Handler, HeadlessExit, HeadlessSpec, Line, RemoveOnDrop, ResultEnd, RunResult, STREAM_STDOUT,
    cap_result, stderr_writer,
};
use crate::lookup::drop_env;
use crate::opencode::args::{Scope, app_mcp_file, merge_mcp, merged_mcp_path};
use crate::opencode::facts::{HERMETIC_ENV, LAYER_ENV};
use crate::opencode::hermetic::EnvWords;
use crate::opencode::stream::parse_event;
use crate::opencode::{env, rules, settings};
use crate::provider::valid_session_id;
use crate::spawn::Streams;

/// The child's environment, its words, and the files that live as long as the run.
pub(super) struct Prepared {
    pub env: Env,
    pub words: EnvWords,
    pub files: RunFiles,
}

/// The scratch folder and the merged file, removed on drop.
pub(super) type RunFiles = (TempDir, Option<RemoveOnDrop>);

/// The inline config of a run: its permissions, the context file, the app's settings and the
/// user's servers to switch off. `user_servers` are the names the CLI lists.
pub(super) fn content(
    spec: &HeadlessSpec,
    user_servers: &[String],
) -> Result<String, crate::error::AgentError> {
    let (permission, tools) = rules::run_permissions(spec)?;
    let mut doc = settings::Doc {
        permission,
        tools,
        ..settings::Doc::default()
    };
    if spec.isolated && !spec.user_mcp.is_empty() {
        doc.mcp = user_servers
            .iter()
            .filter(|name| !spec.user_mcp.contains(name) && !spec.grant_mcp.contains(name))
            .map(|name| (name.clone(), settings::Switch { enabled: false }))
            .collect();
    }
    if let Some(path) = &spec.context_file {
        doc.instructions = vec![path.to_string_lossy().into_owned()];
    }
    if let Some(app) = &spec.app {
        doc.merge_app(app)?;
    }
    doc.encode()
}

fn push(env: &mut Env, name: &str, value: impl Into<std::ffi::OsString>) {
    env.push((name.into(), value.into()));
}

/// The environment of a run over `base`. `config_home` is the redirected home of a run that loads
/// no user config, inside `scratch`.
pub(super) fn prepare(
    spec: &HeadlessSpec,
    scope: Scope,
    base: Env,
    scratch: TempDir,
    config_home: Option<&Path>,
    content: String,
) -> Result<Prepared, crate::error::AgentError> {
    let mut env = env::scrub(base);
    let mut configs: Vec<PathBuf> = spec.mcp_configs.clone();
    configs.extend(app_mcp_file(spec.app.as_ref()).cloned());
    let mut words = EnvWords::default();
    if let Some(config_home) = config_home {
        env = drop_env(env, &LAYER_ENV);
        words.set("XDG_CONFIG_HOME", config_home.to_string_lossy());
        let mut own = vec!["OPENCODE_CONFIG_CONTENT"];
        if !configs.is_empty() {
            own.push("OPENCODE_CONFIG");
        }
        words.unset_layers(&own);
        if spec.hermetic && scope.project {
            words.set(HERMETIC_ENV.0, HERMETIC_ENV.1);
        }
    }
    if !scope.project {
        push(&mut env, "OPENCODE_DISABLE_PROJECT_CONFIG", "1");
        push(&mut env, "OPENCODE_DISABLE_CLAUDE_CODE", "1");
    }
    let mut merged = None;
    match configs.as_slice() {
        [] => {}
        [only] => push(&mut env, "OPENCODE_CONFIG", only),
        [.., last] => {
            let path = merged_mcp_path(last);
            merged = Some(RemoveOnDrop(path.clone()));
            merge_mcp(&path, &configs)?;
            push(&mut env, "OPENCODE_CONFIG", path);
        }
    }
    push(&mut env, "OPENCODE_CONFIG_CONTENT", content);
    Ok(Prepared {
        env,
        words,
        files: (scratch, merged),
    })
}

/// A new 0700 folder for one run.
pub(super) fn scratch() -> Result<TempDir, crate::error::AgentError> {
    Service::host_private()
        .temp_dir(None, "kira-opencode-")
        .map_err(|error| crate::error::AgentError::failed(format!("opencode: {error}")))
}

/// What the events of one run add up to.
#[derive(Default)]
pub(super) struct State {
    pub session_reported: bool,
    error: Option<String>,
    cost: Option<f64>,
    text: Option<String>,
}

impl State {
    /// The closing result; the CLI prints none.
    pub(super) fn result(&self, exit: HeadlessExit) -> RunResult {
        let failed = self.error.is_some() || exit.code != 0;
        RunResult {
            end: if failed {
                ResultEnd::Error
            } else {
                ResultEnd::Done
            },
            cost_usd: self.cost,
            denials: Vec::new(),
            text: cap_result(
                self.error
                    .clone()
                    .or_else(|| self.text.clone())
                    .unwrap_or_default(),
            ),
        }
    }
}

/// Reads the output of a run. `resume` is the id the run continues, which is not reported again.
pub(super) fn streams(
    handler: Arc<dyn Handler>,
    resume: String,
    state: Arc<Mutex<State>>,
) -> Streams {
    let turn = Arc::new(Mutex::new(()));
    let stderr = stderr_writer(Arc::clone(&handler), Arc::clone(&turn));
    let stdout = LineWriter::new(move |raw: String| {
        let _turn = lock(&turn);
        let Some(event) = parse_event(&raw) else {
            if !raw.trim().is_empty() {
                handler.on_line(Line {
                    stream: STREAM_STDOUT,
                    text: raw,
                });
            }
            return;
        };
        let mut state = lock(&state);
        if let Some(id) = event.session_id
            && !state.session_reported
            && valid_session_id(&id)
        {
            state.session_reported = true;
            if id != resume {
                handler.on_session_id(&id);
            }
        }
        state.cost = event.cost.or(state.cost);
        state.text = event.text.or(state.text.take());
        state.error = state.error.take().or(event.error);
        drop(state);
        for line in event.lines {
            handler.on_line(line);
        }
    });
    Streams {
        stdout: Box::new(stdout),
        stderr,
    }
}
