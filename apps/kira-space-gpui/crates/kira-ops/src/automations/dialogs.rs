//! Which Automations dialogs a window has open.

use std::collections::HashMap;

use gpui::{App, Context, Entity};
use kira_core::per_window::PerWindow;

/// What the run dialog opens for: a script, and values to start from.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RunRequest {
    pub(crate) script_id: String,
    pub(crate) prefill: HashMap<String, Vec<String>>,
    /// The task and branch the run is for; both fixed when set.
    pub(crate) task_id: String,
    pub(crate) branch_id: String,
}

impl RunRequest {
    pub(crate) fn script(id: &str) -> Self {
        Self {
            script_id: id.to_owned(),
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct Dialogs {
    /// The run file open in the editor dialog.
    pub(crate) file: Option<String>,
    pub(crate) run: Option<RunRequest>,
    /// The script whose schedule target is being set.
    pub(crate) target: Option<String>,
    /// The script whose schedule runs now, once confirmed.
    pub(crate) run_now: Option<String>,
    /// Whether the runs a restart cut are being reviewed.
    pub(crate) restore: bool,
}

impl Dialogs {
    pub(crate) fn of(window_key: &str, cx: &mut App) -> Entity<Self> {
        PerWindow::of(window_key, cx, |_| Self::default())
    }

    pub(crate) fn open_file(&mut self, file: String, cx: &mut Context<Self>) {
        self.file = Some(file);
        cx.notify();
    }

    pub(crate) fn open_run(&mut self, request: RunRequest, cx: &mut Context<Self>) {
        self.run = Some(request);
        cx.notify();
    }

    pub(crate) fn open_target(&mut self, script_id: String, cx: &mut Context<Self>) {
        self.target = Some(script_id);
        cx.notify();
    }

    pub(crate) fn open_run_now(&mut self, script_id: String, cx: &mut Context<Self>) {
        self.run_now = Some(script_id);
        cx.notify();
    }

    pub(crate) fn open_restore(&mut self, cx: &mut Context<Self>) {
        self.restore = true;
        cx.notify();
    }
}
