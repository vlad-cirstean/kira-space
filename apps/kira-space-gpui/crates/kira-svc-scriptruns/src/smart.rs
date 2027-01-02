//! A smart script: an agent run headless and isolated, which reports its own end over MCP.

use std::ffi::OsString;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::mask::Masker;
use kira_base::sync::lock;
use kira_process::shell::scrub_git_env;
use kira_svc_agentcfg::prepare::{Launch, Prepared};
use kira_svc_agentcfg::servers::Ticked;
use kira_svc_agentmcp::Grant;
use kira_svc_agentmcp::finish::Finish;
use kira_svc_agentmcp::space::{ROLE_STEP, SERVER_NAME};
use kira_svc_agents::error::ErrorKind as AgentErrorKind;
use kira_svc_agents::headless::{Handler, HeadlessSpec, Line, RunResult};
use kira_svc_agents::outcome::Agent;
use kira_svc_agents::provider::{AppConfig, LaunchKind, Provider};
use kira_svc_agents::spawn::{PROMPT_MAX, Spawner};
use kira_svc_runner::launch::RunKind;
use kira_svc_scripts::work_dir;
use kira_wire::scriptruns::{Run, Started};

use crate::decide::{self, Ended, SmartEnd};
use crate::error::RunError;
use crate::headless::{Driven, Ending, record_unstarted};
use crate::live::{Enrolled, Journal, Lane, Runs};
use crate::log_sink::LogSink;
use crate::model::Planned;
use crate::run_files;
use crate::seams::HeldGrant;

/// Reads the parsed output of one run into its log.
pub(crate) struct RunOutput {
    sink: Arc<LogSink>,
    journal: Journal,
    run_id: String,
    result: Mutex<Option<RunResult>>,
}

impl RunOutput {
    pub(crate) fn new(sink: Arc<LogSink>, journal: &Journal, run_id: &str) -> Arc<Self> {
        Arc::new(Self {
            sink,
            journal: journal.clone(),
            run_id: run_id.to_owned(),
            result: Mutex::default(),
        })
    }

    /// The closing result, when the run gave one.
    pub(crate) fn result(&self) -> Option<RunResult> {
        lock(&self.result).take()
    }
}

impl Handler for RunOutput {
    fn on_line(&self, line: Line) {
        self.sink.add(line.stream, &line.text);
    }

    fn on_result(&self, result: RunResult) {
        *lock(&self.result) = Some(result);
    }

    fn on_session_id(&self, id: &str) {
        self.journal.set_session_id(&self.run_id, id);
    }
}

/// Keeps the agent's finish call on the run row, so a run adopted after an update settles with what
/// was reported before it.
pub fn record_finish(journal: &Journal, run_id: &str, finish: &Finish) {
    if let Err(error) = journal.store.set_finish(run_id, finish) {
        tracing::warn!(scope = "scriptruns", run = run_id, %error, "store finish");
    }
}

pub(crate) fn take_finish(runs: &Runs, run_id: &str) -> Option<Finish> {
    runs.journal
        .store
        .take_finish(run_id)
        .unwrap_or_else(|error| {
            tracing::warn!(scope = "scriptruns", run = run_id, %error, "read finish");
            None
        })
}

/// What a run holds until it ends. Files go when this is dropped.
struct Holding {
    ticked: Ticked,
    app: Prepared,
    grant: Box<dyn HeldGrant>,
}

/// Starts a smart run. `existing` says `run` is a waiting row to turn running.
pub async fn launch(
    runs: Arc<Runs>,
    planned: Planned,
    run: Run,
    existing: bool,
) -> Result<Driven, RunError> {
    let entry = runs
        .live()
        .enrol(&run.id, Lane::Smart)
        .map_err(|refused| runs.refusal(refused))?;
    if let Err(why) = work_dir::prepare(&planned.dir) {
        if !existing {
            record_unstarted(&runs, run, &why);
        }
        return Err(RunError::bad_request(why));
    }
    let Some(provider) = planned.agent.clone().filter(|a| a.headless().is_some()) else {
        return Err(RunError::internal("a smart run without an agent to run it"));
    };
    let context_file = match &runs.context_file {
        Some(write) => write().map_err(RunError::internal)?,
        None => None,
    };
    let (ticked, app) = prepare(&runs, &planned, &provider, &run.id, &entry).await?;

    let mut values = planned.secrets.values().to_vec();
    values.extend(ticked.secrets.iter().cloned());
    values.extend(app.secrets.iter().cloned());
    let port = placement(&runs, &planned, provider.as_ref()).await;
    let port = port.filter(|_| runs.seal(&run.id, &values));

    let mut grant = Grant::new(Arc::clone(&provider));
    grant.run_id.clone_from(&run.id);
    grant.task_id.clone_from(&run.task_id);
    grant.space = !run.task_id.is_empty();
    ROLE_STEP.clone_into(&mut grant.role);
    grant.runner_port = port.unwrap_or(0);
    let grant = match runs.tools.grant(grant) {
        Ok(grant) => grant,
        Err(error) => {
            runs.drop_mask(&run.id);
            return Err(error.into());
        }
    };
    if let Err(error) = runs.journal.begin(&run, existing) {
        runs.drop_mask(&run.id);
        grant.release();
        return Err(error);
    }

    let holding = Holding { ticked, app, grant };
    let masker = Masker::new(values.iter().map(|value| value.0.as_str()));
    let started = Started {
        run_id: run.id.clone(),
        terminal: None,
    };
    let launched = Launched {
        planned,
        provider,
        run,
        holding,
        masker,
        context_file,
        placed: port.is_some(),
    };
    let drive: BoxFuture<'static, ()> = Box::pin(drive(runs, launched, entry));
    Ok(Driven { started, drive })
}

/// The ticked servers and the app's agent settings of the run, as files.
async fn prepare(
    runs: &Runs,
    planned: &Planned,
    provider: &Arc<dyn Provider>,
    run_id: &str,
    entry: &Enrolled,
) -> Result<(Ticked, Prepared), RunError> {
    let launch = |stem: String| Launch {
        provider: Arc::clone(provider),
        kind: LaunchKind::Headless,
        dir: run_files::dir(&runs.home),
        stem,
    };
    let ticked = runs
        .servers
        .wire(entry.token(), &launch(run_id.to_owned()), &planned.mcp)
        .await
        .map_err(|error| RunError::bad_request(error.to_string()))?;
    let app = match &runs.settings {
        Some(settings) => settings
            .prepare(entry.token(), &launch(format!("{run_id}-cfg")))
            .await
            .map_err(|error| RunError::bad_request(error.to_string()))?,
        None => Prepared::default(),
    };
    Ok((ticked, app))
}

/// The runner's proxy port when the run can go there. Its end needs only the output the runner
/// journals: a provider that cannot read its output back, a prompt too long for the start frame or
/// a server that keeps no grant stays in this process.
async fn placement(runs: &Runs, planned: &Planned, provider: &dyn Provider) -> Option<u16> {
    if planned.sent.len() > PROMPT_MAX || !runs.stores_grants || provider.streamer().is_none() {
        return None;
    }
    runs.runner_port().await.filter(|&port| port != 0)
}

struct Launched {
    planned: Planned,
    provider: Arc<dyn Provider>,
    run: Run,
    holding: Holding,
    masker: Masker,
    context_file: Option<std::path::PathBuf>,
    placed: bool,
}

/// The ticked MCP set stays the owner's choice per script, never the app's MCP file.
fn without_mcp(app: Option<&AppConfig>) -> Option<AppConfig> {
    let mut app = app?.clone();
    app.files.remove("mcp");
    Some(app)
}

async fn drive(runs: Arc<Runs>, launched: Launched, entry: Enrolled) {
    let Launched {
        planned,
        provider,
        run,
        holding,
        masker,
        context_file,
        placed,
    } = launched;
    let Some(headless) = provider.headless() else {
        return;
    };
    let sink = LogSink::new(
        Arc::clone(&runs.journal.store),
        Arc::clone(&runs.journal.told),
        &run.id,
        masker.clone(),
    );
    let sink = Arc::new(sink);
    let output = RunOutput::new(Arc::clone(&sink), &runs.journal, &run.id);

    let (timeout, timeout_text) = match &runs.smart_limit {
        Some(limit) => (limit.wait, limit.text.clone()),
        None => (planned.timeout, planned.timeout_text.clone()),
    };
    let mut environ = headless.scrub_env(scrub_git_env(runs.environ.clone()));
    environ.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
    environ.extend(
        planned
            .env
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(&value.0))),
    );
    let spawner = match &runs.runner {
        Some(runner) if placed => {
            let gap = Arc::clone(&sink);
            let session = runner.run(
                &run.id,
                RunKind::Script,
                entry.detach_check(),
                Box::new(move || gap.gap()),
            );
            Some(session as Arc<dyn Spawner>)
        }
        _ => None,
    };
    let mut mcp_configs: Vec<_> = holding
        .grant
        .config_path()
        .map(ToOwned::to_owned)
        .into_iter()
        .collect();
    mcp_configs.extend(holding.ticked.mcp_config.clone());
    let hermetic = runs.hermetic.as_ref().is_none_or(|hermetic| hermetic());
    let spec = HeadlessSpec {
        dir: planned.dir.path.clone().into(),
        prompt: planned.sent.clone(),
        session_id: run.session_id.clone(),
        resume: planned.resume.clone(),
        mcp_configs,
        isolated: true,
        user_mcp: holding.ticked.user_mcp.clone(),
        grant_mcp: vec![SERVER_NAME.to_owned()],
        model: planned.smart.model.clone(),
        max_budget_usd: planned.smart.max_budget_usd,
        tools: Some(planned.preview.tools.clone()),
        allowed_tools: planned.preview.allowed_tools.clone(),
        env: environ,
        timeout,
        context_file,
        app: without_mcp(holding.app.app.as_ref()),
        hermetic: hermetic && holding.ticked.user_mcp.is_empty(),
        spawner,
        ..HeadlessSpec::default()
    };

    let exec = async {
        let handler: Arc<dyn Handler> = output.clone();
        let exit = headless.run_headless(entry.token(), spec, handler).await;
        sink.close();
        exit
    };
    let (exit, ()) = tokio::join!(exec, sink.pump());
    let (ended, error) = match exit {
        Ok(exit) => {
            let ended = Ended {
                code: exit.code,
                timed_out: exit.timed_out,
            };
            (ended, None)
        }
        Err(error) if error.kind == AgentErrorKind::Detached => {
            // The agent lives on with its grant and files; the next process adopts it.
            std::mem::forget(holding);
            return;
        }
        Err(error) => (Ended::default(), Some(error.to_string())),
    };
    let Holding { ticked, app, grant } = holding;
    drop((ticked, app));
    grant.release();

    let last_error = sink.last_stderr();
    let finish = take_finish(&runs, &run.id);
    let result = output.result();
    let outcome = decide::smart(SmartEnd {
        cause: entry.cause(),
        finish: finish.as_ref(),
        resume_lost: !planned.resume.is_empty() && headless.resume_lost(&last_error),
        result: result.as_ref(),
        agent: Agent::of(provider.as_ref()),
        ended,
        error: error.as_deref(),
        timeout: &timeout_text,
        budget_usd: planned.smart.max_budget_usd,
        app: &runs.app,
        last_error: &last_error,
    });
    let ending = Ending {
        outcome,
        tail: false,
        sink: &sink,
        masker: &masker,
        claim: planned.claim,
        entry,
    };
    ending.record(&runs, &run.id);
}
