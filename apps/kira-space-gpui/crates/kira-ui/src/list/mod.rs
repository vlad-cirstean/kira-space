//! Virtual list and list keys.
//!
//! gpui-component's `List` takes a delegate and draws its own `ListItem` rows, so a spec cannot
//! read a row's mark, and it has no tree keys, type-ahead or Alt reorder. `VirtualList` keeps
//! gpui's `uniform_list` and adds what the web list has: a container that holds focus, names
//! the active row, and runs the key table of `keys`.

mod edge;
mod keys;
mod sticky;
mod virtual_list;

pub use edge::edge_scroll;
pub use keys::{NavAction, NavRow, Typeahead, navigate};
pub use sticky::STICKY_MAX_ROWS;
pub use virtual_list::{ListHandle, ListRow, RowCtx, VirtualList, virtual_list};
