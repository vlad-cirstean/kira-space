//! Ctrl-click file links in terminal output: resolve and open through the backend, with the
//! session's cwd as fallback for an exited terminal.

use gpui::App;
use kira_query::client;
use kira_wire::bridge::{
    OPENED_FILES_SERVICE_TERMINAL_OPEN, OPENED_FILES_SERVICE_TERMINAL_RESOLVE,
    OpenedFilesTerminalOpenArgs, OpenedFilesTerminalResolveArgs,
};

use crate::log;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLinkTarget {
    pub path: String,
    pub line: Option<i64>,
    pub col: Option<i64>,
}

pub fn resolve_args(
    terminal_id: &str,
    fallback_cwd: &str,
    paths: Vec<String>,
) -> OpenedFilesTerminalResolveArgs {
    OpenedFilesTerminalResolveArgs {
        terminal_id: terminal_id.to_owned(),
        fallback_cwd: fallback_cwd.to_owned(),
        paths,
    }
}

pub fn open_args(
    terminal_id: &str,
    fallback_cwd: &str,
    target: &FileLinkTarget,
) -> OpenedFilesTerminalOpenArgs {
    OpenedFilesTerminalOpenArgs {
        terminal_id: terminal_id.to_owned(),
        fallback_cwd: fallback_cwd.to_owned(),
        path: target.path.clone(),
        line: target.line.unwrap_or(0),
        col: target.col.unwrap_or(0),
    }
}

/// Opens one link; a failure is logged and `on_error` gets its text for the live region.
pub fn open(
    terminal_id: &str,
    fallback_cwd: &str,
    target: &FileLinkTarget,
    on_error: impl FnOnce(String) + 'static,
    cx: &App,
) {
    let call = client::call(
        OPENED_FILES_SERVICE_TERMINAL_OPEN,
        (open_args(terminal_id, fallback_cwd, target),),
        cx,
    );
    cx.spawn(async move |_| {
        if let Err(error) = call.wait().await {
            log::warn("terminalFileLinks", "open failed", Some(&error));
            on_error(error.to_string());
        }
    })
    .detach();
}

/// The subset of `paths` that exist, in the terminal's cwd.
pub async fn resolve(
    terminal_id: &str,
    fallback_cwd: &str,
    paths: Vec<String>,
    cx: &App,
) -> Result<Vec<String>, kira_backend::CallError> {
    client::call(
        OPENED_FILES_SERVICE_TERMINAL_RESOLVE,
        (resolve_args(terminal_id, fallback_cwd, paths),),
        cx,
    )
    .wait()
    .await
    .map(|result| result.paths)
}
