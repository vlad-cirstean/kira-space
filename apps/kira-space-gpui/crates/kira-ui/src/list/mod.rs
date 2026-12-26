//! Virtual list and list keys.
//!
//! gpui-component's `List` takes a delegate and draws its own `ListItem` rows, so a spec cannot
//! read a row's mark, and it has no tree keys, type-ahead or Alt reorder. `VirtualList` keeps
//! gpui's `uniform_list` and adds what the web list has: a container that holds focus, names
//! the active row, and runs the key table of `keys`.

mod edge;
mod keys;
mod list_box;
mod row;
mod sticky;
mod virtual_list;

pub use edge::{drag_ghost, drop_line, edge_scroll};
pub use keys::{NavAction, NavRow, Roving, Typeahead, navigate, roving};
pub use list_box::{ListBox, list_box};
pub use row::{ItemRow, RowLook, list_row, row_action, row_editor, row_press};
pub use sticky::STICKY_MAX_ROWS;
pub use virtual_list::{ListHandle, ListRow, RowCtx, VirtualList, measured_list, virtual_list};

/// Whether a text input holds the focus, so keys and chords are its own.
pub fn text_input_focused(window: &gpui::Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"))
}
