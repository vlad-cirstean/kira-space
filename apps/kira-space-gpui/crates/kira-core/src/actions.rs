//! Typed requests one slice serves for another, so neither depends on the other. A slice serves a
//! request per window from `Slice::register_commands`; any view of that window asks.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{AnyWindowHandle, App, Global, Window, WindowId};
use kira_i18n::messages::catalog::common;

use crate::commands::{Registration, Shared, hold, holder};
use crate::log;
use crate::tabs::repo::Reveal;
use crate::text::t;
use crate::view::toasts::toast_error;

pub trait Action: 'static {
    /// Names the request in the log when nothing serves it.
    const NAME: &'static str;
}

/// Opens a console on a connection, holding `text`.
pub struct OpenConsole {
    pub connection_id: String,
    pub database: Option<String>,
    pub text: String,
}

/// Opens the project panel if it is hidden.
pub struct ShowProjectPanel;

pub struct RevealTab {
    pub tab_id: String,
}

pub struct OpenTask {
    pub task_id: String,
}

pub struct OpenRepo {
    pub repo_id: String,
}

/// Opens a file, at a line when `reveal` holds one. An empty `repo_id` means `path` is a path on
/// this machine, else it is relative to the repository. Served by the git slice.
pub struct OpenFile {
    pub repo_id: String,
    pub path: String,
    pub reveal: Option<Reveal>,
}

/// Opens the review of a branch of a repository. Served by the git slice.
pub struct OpenReview {
    pub repo_id: String,
    pub branch: String,
}

/// Opens the environment editor, on a collection's variables when one is named. Served by the api
/// slice.
pub struct OpenEnvironments {
    pub collection_id: Option<String>,
}

/// Shows a script run. Served by the operations slice.
pub struct OpenRun {
    pub run_id: String,
    /// Titles the tab while the run is not loaded.
    pub label: String,
}

/// Starts a script for an ADE task, or one branch of it. Served by the operations slice.
pub struct RunAutomation {
    pub script_id: String,
    pub task_id: String,
    /// Empty for the whole task.
    pub branch_id: String,
    /// `Some` opens the run dialog holding these parameter values; `None` shows the script's live
    /// tab when it has one.
    pub prefill: Option<BTreeMap<String, Vec<String>>>,
}

/// Acts on a script run. Served by the operations slice.
pub struct RunAction {
    pub run_id: String,
    pub verb: RunVerb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunVerb {
    /// Declines a waiting run, stops a running one.
    Stop,
    Resume,
    Rerun,
}

/// Brings a terminal tab to the front, in whichever workspace holds it. Served by the shell.
pub struct RevealTerminal {
    pub terminal_id: String,
}

/// Shows a connection in the project tree. Served by the connections slice.
pub struct OpenConnection {
    pub connection_id: String,
}

/// Runs an operation of the log again.
pub struct RerunOperation {
    pub op_id: String,
}

/// Runs a logged command again in a console of its connection.
pub struct RerunStatements {
    pub connection_id: String,
    pub path: String,
    pub command: String,
}

impl Action for OpenConsole {
    const NAME: &'static str = "openConsole";
}
impl Action for ShowProjectPanel {
    const NAME: &'static str = "showProjectPanel";
}
impl Action for RevealTab {
    const NAME: &'static str = "revealTab";
}
impl Action for OpenTask {
    const NAME: &'static str = "openTask";
}
impl Action for OpenRepo {
    const NAME: &'static str = "openRepo";
}
impl Action for OpenFile {
    const NAME: &'static str = "openFile";
}
impl Action for OpenReview {
    const NAME: &'static str = "openReview";
}
impl Action for OpenEnvironments {
    const NAME: &'static str = "openEnvironments";
}
impl Action for OpenRun {
    const NAME: &'static str = "openRun";
}
impl Action for RunAutomation {
    const NAME: &'static str = "runAutomation";
}
impl Action for RunAction {
    const NAME: &'static str = "runAction";
}
impl Action for RevealTerminal {
    const NAME: &'static str = "revealTerminal";
}
impl Action for OpenConnection {
    const NAME: &'static str = "openConnection";
}
impl Action for RerunOperation {
    const NAME: &'static str = "rerunOperation";
}
impl Action for RerunStatements {
    const NAME: &'static str = "rerunStatements";
}

type Handler = Rc<dyn Fn(Box<dyn Any>, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct Actions(Shared<(WindowId, TypeId), Handler>);

impl Global for Actions {}

impl Actions {
    /// Once, at start.
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
    }

    /// Serves `A` in `window` until the registration drops.
    pub fn serve<A: Action>(
        window: &Window,
        handler: impl Fn(A, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Registration {
        let key = (window.window_handle().window_id(), TypeId::of::<A>());
        let handler: Handler = Rc::new(move |action, window, cx| {
            if let Ok(action) = action.downcast::<A>() {
                handler(*action, window, cx);
            }
        });
        hold(&cx.global::<Self>().0, key, handler)
    }

    /// Asks `window` to run `action`, once the current update ended. With nothing serving it the
    /// window says so and the call returns `false`.
    pub fn run<A: Action>(action: A, window: AnyWindowHandle, cx: &mut App) -> bool {
        let key = (window.window_id(), TypeId::of::<A>());
        let Some(handler) = holder(&cx.global::<Self>().0, &key) else {
            log::warn("actions", A::NAME, Some(&"nothing serves it"));
            let title = t(cx, common::STATE_FAILED_STATUS, &[]);
            toast_error(window.window_id(), title, cx);
            return false;
        };
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| handler(Box::new(action), window, cx))
                .ok();
        });
        true
    }
}
