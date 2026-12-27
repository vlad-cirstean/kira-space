//! Which runs of the list are live; the run rules themselves are `kira_core::runs`.

use std::collections::HashMap;

use gpui::App;
pub use kira_core::runs::{
    elapsed_text, is_live, run_report, run_trigger_words, state_label, state_variant, upsert_run,
};
use kira_wire::scriptruns::{Run, Trigger};

pub fn live_runs(runs: &[Run]) -> Vec<&Run> {
    runs.iter().filter(|r| is_live(r)).collect()
}

/// The newest running run of each script; `runs` newest first.
pub fn live_by_script(runs: &[Run]) -> HashMap<&str, &Run> {
    let mut out = HashMap::new();
    for run in runs.iter().filter(|r| r.state == "running") {
        out.entry(run.script_id.as_str()).or_insert(run);
    }
    out
}

/// Who started a listed run, for the triggers its row names.
pub fn run_trigger_note(run: &Run, cx: &App) -> Option<String> {
    let noted = [Trigger::ADE, Trigger::SCHEDULED, Trigger::MCP].contains(&run.trigger);
    noted.then(|| run_trigger_words(run, cx))
}
