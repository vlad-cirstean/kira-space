//! What the Automations panel and its runs show, derived from the run files and the run list.

mod actions;
mod ade;
mod confirm;
mod data;
mod dialogs;
mod file_dialog;
mod file_params;
mod file_schedule;
mod file_smart;
mod file_tabs;
mod flow;
mod form_parts;
mod host;
mod live;
mod outcome;
mod panel;
mod params;
mod preview;
mod restore;
mod run_dialog;
pub(crate) mod run_log;
mod run_model;
mod run_view;
mod runs;
mod side;
mod start;
mod strip;
mod target;
mod vars;

pub use panel::{
    PanelRow, command_summary, config_name, free_collection_name, last_scheduled_run,
    panel_is_empty, panel_rows, schedule_text,
};
pub use runs::{
    elapsed_text, is_live, live_by_script, live_runs, run_report, run_trigger_note, state_label,
    state_variant, upsert_run,
};

pub(crate) use actions::run_action;
pub(crate) use confirm::ScheduleConfirm;
pub(crate) use data::observe_scripts;
pub(crate) use file_dialog::FileDialog;
pub(crate) use flow::{Win, open_listed_run, run_for_task};
pub(crate) use form_parts::{BoxHost, Boxes, column, error_line, hint, row};
pub(crate) use host::host;
pub(crate) use params::{Changed, ParamsForm};
pub(crate) use restore::RestoreSheet;
pub(crate) use run_dialog::RunDialog;
pub(crate) use run_model::{list_at, one_or_many, put, strings, text_at};
pub(crate) use run_view::RunView;
pub(crate) use side::SidePanel;
pub(crate) use start::StartView;
pub(crate) use strip::{Part, ScriptStrip};
pub(crate) use target::TargetDialog;
