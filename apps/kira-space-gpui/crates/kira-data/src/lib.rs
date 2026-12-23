//! Data views of a connection: the grid and the SQL console.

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
