//! Dialogs, menus, popovers, tooltips, toasts and the palette view.
//!
//! `gpui-component` ships a `Root`-owned dialog, a `PopupMenu` entity and a notification list.
//! Their rows and buttons are drawn inside the library, so no spec can mark one by its test id, and
//! a dialog needs a `Root` in every window. These widgets draw the same things in place from plain
//! data, with marks, and take the library's `Button`, `Input`, `Tooltip` and `Icon`. Each module
//! names the part the library lacks.
//!
//! Every widget works by keys. Escape closes the top layer only (`Layers`); focus goes back to the
//! element that opened the layer (`FocusReturn`).

pub mod autocomplete;
pub mod chord_latch;
mod chrome;
pub mod confirm;
pub mod dialog;
mod escape;
pub mod layers;
pub mod menu;
mod modes;
pub mod nav;
pub mod palette;
mod parts;
pub mod popover;
pub mod prompt;
pub mod surface;
pub mod toast;
pub mod tooltip;

use std::rc::Rc;

use gpui::{App, Window};

/// A widget's callback. The host runs its own state change inside it.
pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

pub use autocomplete::{Autocomplete, Completion, autocomplete};
pub use confirm::{Confirm, ConfirmIds, Tone, confirm};
pub use dialog::{Dialog, DialogSize, dialog};
pub use escape::{WindowEscape, window_escape};
pub use layers::{FocusReturn, LayerId, Layers};
pub use menu::{ContextMenu, Menu, MenuEntry, MenuState, NoteLine, context_menu, menu};
pub use palette::{Palette, PaletteItem, PaletteQuery, palette};
pub use popover::{PointPopover, point_popover};
pub use prompt::{TextPrompt, text_prompt};
pub use toast::{Toast, ToastData, ToastKind, ToastQueue, toast};
pub use tooltip::{
    DelayedTooltip, DismissChords, FocusCarded, TooltipCard, focus_carded, tooltip, tooltip_below,
    tooltip_card, tooltip_of,
};
