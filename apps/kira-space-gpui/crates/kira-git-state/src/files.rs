//! The picked file, list shape and filter of a changed-files list.

use crate::view_state::FileListMode;

#[derive(Debug, Default)]
pub struct FileCursor {
    pub selected: Option<usize>,
    pub mode: FileListMode,
    pub filter: String,
}

impl FileCursor {
    /// Another list: the pick goes, shape and filter stay.
    pub fn reset(&mut self) {
        self.selected = None;
    }
}
