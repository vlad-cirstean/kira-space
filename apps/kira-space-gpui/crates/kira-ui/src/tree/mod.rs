//! Tree and reorder.
//!
//! gpui-component's `Tree` draws each row through a `ListItem` its builder returns, so a row cannot
//! carry a mark (depth, selected, key) and has no type-ahead. This tree flattens the data
//! (`rows`), draws rows through `VirtualList` and keeps only the expansion set itself. `reorder`
//! holds the move arithmetic for drag and Alt+Up/Down.

mod reorder;
mod row;
mod rows;
mod widget;

pub use reorder::{drop_slot, landing, move_key};
pub use row::{
    DRAGGED_ALPHA, RowShell, drag_count, drop_into, matched_text, pick_row, roomy_row, row_box,
    row_shell, row_shell_marked, row_surface, twisty_button,
};
pub use rows::{NodeExtra, TreeNode, TreeRow, flatten, reveal};
pub use widget::{Tree, tree};
