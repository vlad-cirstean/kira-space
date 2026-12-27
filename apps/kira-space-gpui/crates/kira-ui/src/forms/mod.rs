//! Fields, inputs, selects, toggles and the save bar.

mod boxes;
mod choice;
mod date;
mod field;
mod field_table;
mod inline_edit;
mod input;
mod save_bar;
mod suggest;

pub use boxes::{BoxHost, Boxes, TextBox, Typed};
pub(crate) use choice::check_square;
pub use choice::{
    Change, Choice, FormCheckbox, FormRadioGroup, FormSelect, FormSwitch, Listed, Pick, SelectSize,
    TagsInput, ToggleGroup, ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, form_checkbox,
    form_radio, form_radio_group, form_select, form_switch, icon_switch, pick_select, single_pick,
    tags_input, toggle_button, toggle_button_tipped, toggle_group, view_checkbox,
};
pub use date::{DateField, date_field};
pub use field::{Field, Orientation, SectionHeading, field, field_legend, section_heading};
pub use field_table::{FieldRow, FieldTable, FieldTableSpec, FieldsChanged};
pub use inline_edit::{EditLogic, InlineEdit, Step};
pub use input::{
    Align, BoxLook, CellTextarea, FormInput, FormTextarea, InputAppearance, InputGroup, InputSize,
    NumberStepper, SearchField, SecretInput, cell_textarea, error_block, error_text, field_error,
    form_input, form_textarea, framed, input_group, number_stepper, search_field, secret_input,
    sync_placeholder, sync_value,
};
pub use save_bar::{SaveBar, save_bar};
pub use suggest::{
    MAX_VISIBLE, Offer, Offers, SuggestField, SuggestMode, SuggestSource, Tint, closing, narrow,
    pair_wrapping, rank, tint_layer,
};
