//! Runs the fetched installer until it has staged the new bundle, then lets it live on: it swaps
//! the bundle once the app's process is gone. The cost of fetching it: an old app runs logic it
//! never shipped with, so an incompatible contract marker refuses it.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jiff::tz::TimeZone;
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::{
    CORE_APP_UPDATE_CANCELED_BODY, CORE_APP_UPDATE_IN_PROGRESS_BODY,
    CORE_APP_UPDATE_NOT_RELEASE_BODY, CORE_APP_UPDATE_TIMED_OUT_BODY,
};
use kira_messages::text::backend::{
    CoreAppUpdateDownloadFailedBody, CoreAppUpdateInstallerStoppedBody,
    CoreAppUpdateLogOpenFailedBody, CoreAppUpdateStageFailedBody,
};
use kira_process::handoff::{Handoff, handoff};
use kira_release::consts::{
    CANCEL_GRACE, HANDOFF_GRACE, MAX_SCRIPT_BYTES, SCRIPT_TIMEOUT, STAGE_TIMEOUT,
};
use kira_release::script::check_script;
use kira_release::version::{is_release_build, release_version};
use kira_service::{Ctx, ServiceError, codes};
use tempfile::TempPath;
use tokio_util::sync::CancellationToken;

use crate::fetch;

/// The installer cuts its own log here.
const MAX_LOG: u64 = 1 << 20;
const TAIL: u64 = 4 << 10;
/// Descriptor 3 carries the installer's notice, on the pipe that was its output; what it prints
/// goes to the log.
const REDIRECT: &str = r#"exec /bin/sh "$0" "$@" 3>&1 1>&2"#;

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Staging(CancellationToken),
    /// The swap must not stop.
    HandedOff,
}

pub(crate) struct Target {
    pub(crate) running: String,
    pub(crate) agent: String,
    /// The process the installer waits for before it swaps the bundle.
    pub(crate) wait_pid: u32,
    pub(crate) script_url: String,
    pub(crate) log: PathBuf,
}

pub(crate) struct Installer {
    target: Target,
    state: Mutex<State>,
}

/// Gives the state back when an install ends, whichever way.
struct Staging<'a> {
    installer: &'a Installer,
    handed_off: bool,
}

impl Drop for Staging<'_> {
    fn drop(&mut self) {
        *lock(&self.installer.state) = if self.handed_off {
            State::HandedOff
        } else {
            State::Idle
        };
    }
}

fn stage_failed(cause: impl std::fmt::Display) -> ServiceError {
    let text = CoreAppUpdateStageFailedBody { cause: &cause };
    ServiceError::text(codes::INTERNAL, text)
}

impl Installer {
    pub(crate) fn new(target: Target) -> Self {
        Self {
            target,
            state: Mutex::default(),
        }
    }

    /// Acts only while staging.
    pub(crate) fn cancel(&self) {
        if let State::Staging(cancel) = &*lock(&self.state) {
            cancel.cancel();
        }
    }

    /// Runs the installer for `tag` and answers once the new bundle is staged and verified, before
    /// the swap.
    pub(crate) async fn stage(&self, ctx: &Ctx, tag: &str) -> Result<(), ServiceError> {
        if release_version(tag).is_none() {
            return Err(stage_failed(format!("invalid release tag {tag:?}")));
        }
        let cancel = CancellationToken::new();
        {
            let mut state = lock(&self.state);
            if !is_release_build(&self.target.running) {
                let text = CORE_APP_UPDATE_NOT_RELEASE_BODY.text();
                return Err(ServiceError::text(codes::UNSUPPORTED, text));
            }
            if !matches!(*state, State::Idle) {
                let text = CORE_APP_UPDATE_IN_PROGRESS_BODY.text();
                return Err(ServiceError::text(codes::CONFLICT, text));
            }
            *state = State::Staging(cancel.clone());
        }
        let mut staging = Staging {
            installer: self,
            handed_off: false,
        };
        let deadline = tokio::time::Instant::now() + STAGE_TIMEOUT;
        let stopped = async {
            tokio::select! {
                () = cancel.cancelled() => Stop::Cancelled,
                () = ctx.cancelled() => Stop::Cancelled,
                () = tokio::time::sleep_until(deadline) => Stop::TimedOut,
            }
        };
        tokio::pin!(stopped);
        let (mut child, script) = tokio::select! {
            started = self.start(ctx, tag) => started?,
            stop = &mut stopped => return Err(stop.error()),
        };
        let line = tokio::select! {
            line = child.first_line() => Ok(line.unwrap_or_default().unwrap_or_default()),
            stop = &mut stopped => Err(stop),
        };
        let line = match line {
            Ok(line) => line,
            Err(stop) => {
                child.end(CANCEL_GRACE).await?;
                return Err(stop.error());
            }
        };
        if line.strip_prefix("staged ") == Some(tag) {
            // The shell holds the script open, so removing it is safe.
            drop(script);
            child.release();
            staging.handed_off = true;
            return Ok(());
        }
        child.wait(HANDOFF_GRACE).await;
        let cause = match line.strip_prefix("staged ") {
            Some(other) => format!("installer staged {other}, want {tag}"),
            None => tail_error(&self.target.log),
        };
        let text = CoreAppUpdateInstallerStoppedBody { cause: &cause };
        Err(ServiceError::text(codes::INTERNAL, text))
    }

    /// Fetches the installer and starts it.
    async fn start(&self, ctx: &Ctx, tag: &str) -> Result<(Handoff, TempPath), ServiceError> {
        let target = &self.target;
        let body = fetch::get(
            &target.script_url,
            &target.agent,
            MAX_SCRIPT_BYTES,
            SCRIPT_TIMEOUT,
        )
        .await
        .map_err(|cause| cause.to_string())
        .and_then(|body| check_script(&body).map(|()| body))
        .map_err(|cause| {
            let text = CoreAppUpdateDownloadFailedBody { cause: &cause };
            ServiceError::text(codes::INTERNAL, text)
        })?;
        let script = write_script(&body).map_err(stage_failed)?;
        let now = ctx.clock().now().with_time_zone(TimeZone::UTC);
        let log =
            open_log(target, &now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()).map_err(|cause| {
                let text = CoreAppUpdateLogOpenFailedBody { cause: &cause };
                ServiceError::text(codes::INTERNAL, text)
            })?;
        let argv: Vec<OsString> = [
            "/bin/sh".into(),
            "-c".into(),
            REDIRECT.into(),
            script.as_os_str().to_owned(),
            format!("--wait-pid={}", target.wait_pid).into(),
            "--notify-fd=3".into(),
            format!("--tag={tag}").into(),
        ]
        .into();
        let child = handoff(&argv, kira_process::own_env(), log)
            .map_err(|e| stage_failed(format!("start installer: {e}")))?;
        Ok((child, script))
    }
}

#[derive(Clone, Copy)]
enum Stop {
    Cancelled,
    TimedOut,
}

impl Stop {
    fn error(self) -> ServiceError {
        match self {
            Self::Cancelled => {
                ServiceError::text(codes::CANCELLED, CORE_APP_UPDATE_CANCELED_BODY.text())
            }
            Self::TimedOut => {
                ServiceError::text(codes::TIMEOUT, CORE_APP_UPDATE_TIMED_OUT_BODY.text())
            }
        }
    }
}

/// A file only the person may run, removed when dropped.
fn write_script(body: &[u8]) -> io::Result<TempPath> {
    let mut file = tempfile::Builder::new()
        .prefix("kira-install-")
        .suffix(".sh")
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempfile()?;
    file.write_all(body)?;
    Ok(file.into_temp_path())
}

/// The log the installer writes to, headed by this run.
fn open_log(target: &Target, now: &str) -> io::Result<File> {
    if let Some(folder) = target.log.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    if fs::metadata(&target.log).is_ok_and(|info| info.len() > MAX_LOG) {
        OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&target.log)?;
    }
    let mut log = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(&target.log)?;
    writeln!(
        log,
        "---- {now} self-update app=Kira Space version={} pid={} wait-pid={} ----",
        target.running,
        std::process::id(),
        target.wait_pid,
    )?;
    Ok(log)
}

/// The last `ERROR:` line of the log's end, else its last line: the detail of a failed install.
fn tail_error(log: &Path) -> String {
    let tail = || -> io::Result<String> {
        let mut file = File::open(log)?;
        let from = file.metadata()?.len().saturating_sub(TAIL);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    let text = tail().unwrap_or_default();
    let mut lines = text.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let last = lines.clone().next();
    lines
        .find(|line| line.starts_with("ERROR:"))
        .or(last)
        .map_or_else(|| format!("see {}", log.display()), str::to_owned)
}
