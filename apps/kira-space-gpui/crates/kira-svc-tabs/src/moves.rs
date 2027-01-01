//! The argument checks of a tab move, which window positions then carry out.

use std::collections::HashSet;

use kira_service::ServiceError;
use kira_wire::bridge::TabsMoveArgs;

use crate::kind;

const MAX_MOVE_TABS: usize = 100;
const MAX_SNAPSHOT_BYTES: usize = 16 << 20;

/// `terminals`: this build can move a terminal's session. `windows`: it can open a window.
pub fn validate_move(
    args: &TabsMoveArgs,
    terminals: bool,
    windows: bool,
) -> Result<(), ServiceError> {
    if args.window_key.is_empty() {
        return Err(ServiceError::required("windowKey"));
    }
    let destinations = [
        !args.target.is_empty(),
        args.new_window,
        args.drop.is_some(),
    ];
    if destinations.into_iter().filter(|set| *set).count() != 1 {
        return Err(ServiceError::contract(
            "exactly one of target, newWindow, drop is required",
        ));
    }
    if args.target == args.window_key {
        return Err(ServiceError::contract("target window is the source window"));
    }
    if args.tabs.is_empty() || args.tabs.len() > MAX_MOVE_TABS {
        return Err(ServiceError::contract(format!(
            "tabs: 1 to {MAX_MOVE_TABS} tabs per move"
        )));
    }
    let mut seen = HashSet::new();
    let mut snapshots = 0;
    for entry in &args.tabs {
        let tab = &entry.tab;
        let refused = |why: String| Err(ServiceError::contract(why));
        kind::validate(tab).map_err(ServiceError::contract)?;
        if !seen.insert(tab.id.as_str()) {
            return refused(format!("tab {} is repeated", tab.id));
        }
        if !kind::movable(tab) {
            return refused(format!(
                "tab {}: kind {:?} cannot move between windows",
                tab.id, tab.kind
            ));
        }
        if entry.terminal.is_some() && tab.kind != "terminal" {
            return refused(format!(
                "tab {}: terminal payload on a {} tab",
                tab.id, tab.kind
            ));
        }
        if tab.kind == "terminal" && !terminals {
            return refused("this build cannot move terminals".to_owned());
        }
        if let Some(terminal) = &entry.terminal {
            snapshots += terminal.snapshot.len();
        }
    }
    if snapshots > MAX_SNAPSHOT_BYTES {
        return Err(ServiceError::contract(format!(
            "terminal snapshots total over {MAX_SNAPSHOT_BYTES} bytes"
        )));
    }
    if !windows {
        return Err(ServiceError::contract("this build cannot open a window"));
    }
    Ok(())
}
