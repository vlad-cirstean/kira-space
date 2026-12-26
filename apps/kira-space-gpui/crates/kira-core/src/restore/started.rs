//! The terminals a restore starts, and the wait for them: for a script cut by a restart and for an
//! agent's terminal alike.

use std::collections::HashMap;

use gpui::App;
use kira_wire::scriptruns::{RestoreItem, TerminalStart};

use crate::tabs::repo::TerminalLaunch;
use crate::terminals::{Launch, START_SIZE, TerminalStore};

/// The tab launch of a restored script.
pub fn script_tab(item: &RestoreItem, token: String) -> TerminalLaunch {
    TerminalLaunch {
        command: item.command.clone(),
        label: item.script_name.clone(),
        color: Some(item.color.clone()),
        kind: Some("script".into()),
        script_id: item.script_id.clone(),
        launch_token: token,
        task_id: item.task_id.clone(),
        branch_id: item.branch_id.clone(),
        ..TerminalLaunch::default()
    }
}

/// The terminal of a restored script, in the tab `tab_id`.
pub fn script_launch(item: &RestoreItem, tab_id: String, terminal: &TerminalStart) -> Launch {
    Launch {
        tab_id,
        cwd: terminal.cwd.clone(),
        command: item.command.clone(),
        launch_kind: "script".into(),
        script_id: item.script_id.clone(),
        launch_token: terminal.token.clone(),
        ..Launch::default()
    }
}

/// Terminals started and not answered yet, by row id.
#[derive(Default)]
pub struct Starting(Vec<(String, String)>);

impl Starting {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Starts `launch` now: a tab's view would only start it once shown. No view has measured it.
    pub fn open(&mut self, row: &str, window_key: &str, launch: Launch, cx: &mut App) {
        self.0.push((row.to_owned(), launch.tab_id.clone()));
        let launch = Launch {
            cols: START_SIZE.0,
            rows: START_SIZE.1,
            window_key: window_key.to_owned(),
            ..launch
        };
        TerminalStore::shared(cx).update(cx, |store, cx| store.open(launch, cx));
    }

    /// Moves the failures into `errors`; true once every terminal answered.
    pub fn settle(&mut self, errors: &mut HashMap<String, String>, cx: &mut App) -> bool {
        let store = TerminalStore::shared(cx);
        errors.extend(store.read(cx).take_failed(&mut self.0));
        self.0.is_empty()
    }
}
