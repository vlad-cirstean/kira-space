//! Buttons, badges, chips, cards, alerts and the other plain controls.

mod badge;
mod button;
mod clamped;
mod code_block;
mod kbd;
mod measured_flag;
mod press;
mod query;
mod quiet;
mod row_error;
mod save_error;
mod script_progress;
mod segment;
mod spinner;
mod split_button;
mod status;
mod surface;
mod tone;
mod tool_button;

pub use badge::{
    Badge, BadgeVariant, ChipVariant, Hue, badge, branch_chip, chip, colour_chip,
    named_colour_chip, named_value_chip, path_chip, value_chip,
};
pub use button::{
    ActionButton, ButtonSize, ButtonVariant, DISABLED_ALPHA, Outline, action_button, picker_trigger,
};
pub use clamped::{Clamped, clamped};
pub use code_block::{CodeBlock, code_block, op_log_code_block};
pub use kbd::{Chord, kbd};
pub use press::{
    Face, FaceKind, Faced, LinkLook, MenuAt, Press, RowMenu, bounds_probe, double_press, focus_for,
    inner_press, is_menu_key, is_popup_key, link_words, measured, pointer_menu, pointer_press,
    press, press_at, press_face, pressable, radio_press, reorder_step, split_press, value_button,
};
pub use query::{QueryLabels, QueryState, QueryVariant, QueryView, query_view};
pub use quiet::{
    ClippedTip, clipped, clipped_inked, clipped_medium, clipped_tip, cut, data_of, data_text,
    failure_words, failure_words_of, field_help, glyph_line, glyph_line_sm, hint, hint_of, inked,
    inked_medium, inked_of, inked_semibold, medium_of, muted, muted_label, muted_label_noted,
    muted_of, muted_sm, muted_sm_of, muted_xs_of, note, note_of, path_line, quoted, remark, sized,
    sized_of, status_letter, subtle, text_with_data, toned, toned_icon, toned_of, ui_of, unbroken,
};
pub use row_error::{ErrorChip, ROW_CONTROL, error_chip, full_error, row_error};
pub use save_error::{SaveError, save_error};
pub use script_progress::{ScriptProgress, ScriptState, script_progress};
pub(crate) use segment::segment;
pub use spinner::{SPINNER_DELAY, SpinnerIcon, delayed, spinner, spinner_line};
pub use split_button::{SplitButton, split_button, split_button_at};
pub use status::{
    DotShape, colour_dot, filled_mark, meter, progress, progress_toned, ring_mark, shaped_dot,
    skeleton, sparkline, status_dot, swatch,
};
pub(crate) use surface::fold_head;
pub use surface::{
    Alert, AlertVariant, Card, CardVariant, Disclosure, EmptyState, ErrorAlert, InlineKind,
    InlineState, KeyValueColumns, KeyValueDensity, KeyValueRow, alert, card, detail_section,
    disclosure, empty_state, error_alert, error_alert_around, flush_detail_section, inline_state,
    key_value_list, key_value_row, module_start,
};
pub use tone::{DATA_FONT, TINT, Tone, tint};
pub use tool_button::{
    Copied, CopyButton, close_button, copy_button, icon_button, remove_button, reset_button,
    show_more, tool_button,
};
