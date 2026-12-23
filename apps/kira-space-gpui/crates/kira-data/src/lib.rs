//! Data views of a connection: the grid and the SQL console.

// Declared ahead of their first use: Cargo denies an unused dependency.
use gpui as _;
use gpui_component as _;
use kira_editor as _;
use kira_grid as _;
use kira_i18n as _;
use kira_query as _;
use kira_studio as _;
use kira_ui as _;
use kira_wire as _;
use serde as _;
use serde_json as _;

mod console;
mod grid;
mod view;

use kira_core::slices::Slice;

pub struct DataSlice;

impl Slice for DataSlice {
    fn name(&self) -> &'static str {
        "data"
    }
}
