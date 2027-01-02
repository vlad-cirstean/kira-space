//! OpenCode: the only module that knows the `opencode` CLI's flags, output, config documents and
//! tool names.

mod args;
mod env;
mod facts;
mod hermetic;
mod hooks;
mod install;
mod models;
pub mod port;
mod rules;
mod run;
mod sandbox;
mod servers;
mod sessions;
mod settings;
mod stream;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_process::probe::Cache;
use kira_process::run::Env;
use tokio_util::sync::CancellationToken;

use crate::error::{AgentError, ErrorKind};
use crate::headless::{
    Handler, HeadlessExit, HeadlessSpec, ScriptRun, capture, capture_script, check_spec,
    login_argv, run_script,
};
use crate::hermetic::Isolator;
use crate::lookup::{Cli, Lookup};
use crate::provider::{
    AgentSettings, LaunchKind, ModelLister, NativeConfig, SessionLocator, SessionQuery,
};
use crate::roles::cli_roles;
use crate::user_servers::UserServers;

pub use facts::{ID, default_system_paths};
pub use hermetic::{Inert, Links, LoginProfile, Profile};
pub use install::OpencodeInstaller;

const MODEL_LIST_TIMEOUT: Duration = Duration::from_secs(30);
const SESSION_LIST_TIMEOUT: Duration = Duration::from_secs(10);

/// What the provider needs from outside.
pub struct Seams {
    pub lookup: Arc<Lookup>,
    /// The places probed outside the user's home; the app passes [`default_system_paths`].
    pub system_paths: Vec<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub links: Arc<dyn Links>,
    pub profile: Arc<dyn Profile>,
    /// The list state an isolated run shares with the server picker.
    pub user_servers: Arc<UserServers>,
}

pub struct Opencode {
    cli: Cli,
    clock: Arc<dyn Clock>,
    redirect: hermetic::Redirect,
    user_servers: Arc<UserServers>,
    installer: OpencodeInstaller,
    models: Cache<Result<Vec<String>, AgentError>>,
}

impl Opencode {
    pub fn new(seams: Seams) -> Self {
        let clock = seams.clock;
        let cli = Cli::new(seams.lookup, seams.system_paths, facts::cli_spec);
        Self {
            installer: OpencodeInstaller::new(cli.clone()),
            redirect: hermetic::Redirect::new(Arc::clone(&clock), seams.links, seams.profile),
            models: Cache::new(
                Arc::clone(&clock),
                |listed: &Result<Vec<String>, _>| match listed {
                    Ok(ids) if !ids.is_empty() => models::TTL,
                    _ => Duration::ZERO,
                },
            ),
            cli,
            user_servers: seams.user_servers,
            clock,
        }
    }

    fn render(
        &self,
        settings: &AgentSettings,
        _kind: LaunchKind,
    ) -> Result<NativeConfig, AgentError> {
        settings::render(settings)
    }

    async fn headless_run(
        &self,
        cancel: &CancellationToken,
        spec: HeadlessSpec,
        handler: Arc<dyn Handler>,
    ) -> Result<HeadlessExit, AgentError> {
        let unsupported = |why: String| Err(AgentError::new(ErrorKind::Unsupported, why));
        check_spec("opencode", &spec)?;
        if spec.max_budget_usd > 0.0 {
            return unsupported("OpenCode can't cap a run's cost.".to_owned());
        }
        if !spec.model.is_empty() && !facts::catalog().valid(&spec.model) {
            return unsupported(format!(
                "OpenCode has no model {} to choose here.",
                spec.model
            ));
        }
        self.cli.require_run(cancel, spec.bin.as_deref()).await?;
        // Held to the end of the run.
        let prepared = self.prepare(cancel, &spec).await?;
        let script = args::headless_script(&spec, prepared.words);
        let argv = login_argv(&self.cli.environ(), &script);
        let since_epoch = self.clock.now().timestamp().as_millisecond();
        let started = UNIX_EPOCH + Duration::from_millis(u64::try_from(since_epoch).unwrap_or(0));
        let state = Arc::new(Mutex::new(run::State::default()));
        let streams = run::streams(
            Arc::clone(&handler),
            spec.resume.clone(),
            Arc::clone(&state),
        );
        let script_run = ScriptRun {
            argv,
            env: prepared.env,
            dir: spec.dir.clone(),
            prompt: spec.prompt,
            timeout: spec.timeout,
            // The run's files are on this machine, and the provider has no `Streamer`.
            spawner: None,
        };
        let exit = run_script(cancel, script_run, streams, &handler).await?;
        drop(prepared.files);
        // The stream can end without an id, so the CLI is asked for the session it started.
        if spec.resume.is_empty() && !lock(&state).session_reported {
            let query = SessionQuery {
                cwd: &spec.dir,
                since: started,
                taken: &|_| false,
            };
            let found = self.find_session(&CancellationToken::new(), query).await;
            if let Ok(id) = found
                && !id.is_empty()
            {
                handler.on_session_id(&id);
            }
        }
        if !exit.timed_out && !exit.cancelled {
            let result = lock(&state).result(exit);
            handler.on_result(result);
        }
        Ok(exit)
    }

    async fn prepare(
        &self,
        cancel: &CancellationToken,
        spec: &HeadlessSpec,
    ) -> Result<run::Prepared, AgentError> {
        let users = if spec.isolated && !spec.user_mcp.is_empty() {
            let environ = self.cli.environ();
            let listed = self
                .user_servers
                .list(cancel, self, &servers::ListServers, environ, &spec.dir)
                .await?;
            listed.into_iter().map(|server| server.name).collect()
        } else {
            Vec::new()
        };
        let content = run::content(spec, &users)?;
        let scratch = run::scratch()?;
        let own = self.cli.environ();
        let base: Env = if spec.env.is_empty() {
            own.clone()
        } else {
            spec.env.clone()
        };
        let scope = args::scope_of(spec);
        let config_home = if scope.user {
            None
        } else {
            let home = self
                .redirect
                .fill(cancel, scratch.path(), &base, &own)
                .await?;
            Some(home)
        };
        run::prepare(spec, scope, base, scratch, config_home.as_deref(), content)
    }

    async fn models_listed(&self, cancel: &CancellationToken) -> Result<Vec<String>, AgentError> {
        self.models
            .get(cancel, "models", || async {
                self.cli.require(cancel, "").await?;
                let env = env::scrub(self.cli.environ());
                let script = "exec opencode models";
                capture_script(cancel, script, None, &env, MODEL_LIST_TIMEOUT)
                    .await
                    .map(|out| models::parse_models(&out))
                    .map_err(|error| AgentError::failed(format!("opencode models: {error}")))
            })
            .await
    }

    async fn session_found(
        &self,
        cancel: &CancellationToken,
        query: SessionQuery<'_>,
    ) -> Result<String, AgentError> {
        let bin = self.cli.require(cancel, "").await?;
        let env = env::scrub(self.cli.environ());
        let args = ["session", "list", "--format", "json", "-n", "20"].map(OsString::from);
        let out = capture(
            cancel,
            &bin,
            &args,
            Some(query.cwd),
            &env,
            SESSION_LIST_TIMEOUT,
        )
        .await
        .map_err(|error| AgentError::failed(format!("opencode session list: {error}")))?;
        Ok(
            sessions::parse_session_list(&out, &query).unwrap_or_else(|| {
                tracing::warn!(
                    scope = "harness",
                    bytes = out.len(),
                    "opencode: session list output not understood"
                );
                String::new()
            }),
        )
    }
}

cli_roles!(
    Opencode, product: facts::LABEL, missing: missing,
    own: {
        fn headless_label(&self) -> &'static str {
            "opencode run"
        }

        fn model_label(&self, alias: &str) -> String {
            if alias == facts::DEFAULT_MODEL {
                "OpenCode default model".to_owned()
            } else {
                alias.to_owned()
            }
        }

        fn model_lister(&self) -> Option<&dyn ModelLister> {
            Some(self)
        }

        fn isolator(&self) -> Option<&dyn Isolator> {
            Some(self)
        }

        fn session_locator(&self) -> Option<&dyn SessionLocator> {
            Some(self)
        }

        /// No cost cap flag or config exists (unverified).
        fn caps_cost(&self) -> bool {
            false
        }

        /// The plugin posts a session's creation without waiting, so the brief is one more
        /// instructions file.
        fn takes_brief_file(&self) -> bool {
            true
        }
    }
);

fn missing() -> AgentError {
    AgentError::cli_missing(facts::LABEL, &[])
}

impl ModelLister for Opencode {
    /// `bin` is not used: the list runs through the login shell.
    fn list_models<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        _bin: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, AgentError>> {
        Box::pin(self.models_listed(cancel))
    }
}

impl SessionLocator for Opencode {
    fn find_session<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        query: SessionQuery<'a>,
    ) -> BoxFuture<'a, Result<String, AgentError>> {
        Box::pin(self.session_found(cancel, query))
    }
}

impl Isolator for Opencode {
    fn isolate<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        dir: &'a Path,
        environ: &'a [(OsString, OsString)],
    ) -> BoxFuture<'a, Result<(), AgentError>> {
        Box::pin(async move {
            let environ = environ.to_vec();
            let own = self.cli.environ();
            self.redirect
                .fill(cancel, dir, &environ, &own)
                .await
                .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests;
