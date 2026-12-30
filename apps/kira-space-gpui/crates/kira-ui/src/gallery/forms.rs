//! Gallery page of the `forms` family: every widget in every state.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Task, Window, div, px,
};
use gpui_component::IndexPath;
use gpui_component::date_picker::DatePickerState;
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::select::SelectState;

use super::controls::section;
use crate::forms::pair_wrapping;
use crate::forms::{
    Align, Choice, InlineEdit, InputAppearance, InputSize, Orientation, Pick, SelectSize, Tint,
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, cell_textarea, date_field, error_text,
    field, field_legend, form_checkbox, form_input, form_radio, form_radio_group, form_select,
    form_switch, form_textarea, icon_switch, input_group, number_stepper, pick_select, save_bar,
    search_field, secret_input, section_heading, single_pick, sync_placeholder, tags_input,
    tint_layer, toggle_button, toggle_group,
};
use crate::icon::icon;
use crate::mark::text;
use crate::scale::Height;
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths};
use crate::{Fit, Width};

/// The widgets this page draws, one name per public widget of `forms`.
pub const WIDGETS: &[&str] = &[
    "field",
    "form_input",
    "form_textarea",
    "input_group",
    "search_field",
    "secret_input",
    "number_stepper",
    "form_select",
    "pick_select",
    "pair_wrapping",
    "form_checkbox",
    "form_radio",
    "form_radio_group",
    "field_legend",
    "section_heading",
    "tint_layer",
    "form_switch",
    "toggle_button",
    "toggle_group",
    "icon_switch",
    "tags_input",
    "inline_edit",
    "save_bar",
    "error_text",
    "date_field",
    "cell_textarea",
];

pub struct FormsGallery {
    /// One state per input: two editors on one state would share a focus handle.
    inputs: HashMap<&'static str, Entity<InputState>>,
    area: Entity<TextareaState>,
    area_invalid: Entity<TextareaState>,
    area_readonly: Entity<TextareaState>,
    area_cell: Entity<TextareaState>,
    date: Entity<DatePickerState>,
    tag_input: Entity<InputState>,
    select: Entity<SelectState<Vec<Choice>>>,
    picks: Entity<SelectState<Vec<Pick>>>,
    inline: Entity<InlineEdit>,
    tags: Vec<SharedString>,
    checked: bool,
    switched: bool,
    radio: Option<usize>,
    toggled: Vec<SharedString>,
    visible: bool,
    dirty: bool,
}

/// Each input's test id, placeholder and starting value.
const INPUTS: &[(&str, &str, &str)] = &[
    ("input-lg", "Name", ""),
    ("input-pair", "Name", ""),
    ("input-tinted", "Name", "kira-space"),
    ("input-kira", "Name", "kira-space"),
    ("input-fluid", "Name", "kira-space"),
    ("input-touch", "Name", "kira-space"),
    ("input-inline", "Name", "kira-space"),
    ("input-invalid", "Name", "kira-space"),
    ("input-disabled", "Name", "kira-space"),
    ("input-readonly", "Name", "kira-space"),
    ("field-input", "Name", ""),
    ("field-invalid", "Name", "kira-space"),
    ("field-responsive", "Name", "kira-space"),
    ("field-narrow", "Name", "kira-space"),
    ("group-input", "Amount", ""),
    ("group-invalid-input", "Amount", ""),
    ("group-disabled-input", "Amount", ""),
    ("search", "Search", ""),
    ("search-filled", "Name", "kira-space"),
    ("secret", "Token", "s3cret"),
    ("secret-saved", "Name", ""),
    ("number", "Count", "12"),
    ("number-disabled", "Count", "12"),
];

fn input_state(
    placeholder: &'static str,
    value: &'static str,
    window: &mut Window,
    cx: &mut Context<FormsGallery>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

impl FormsGallery {
    fn state(&self, testid: &str) -> &Entity<InputState> {
        &self.inputs[testid]
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs = INPUTS
            .iter()
            .map(|(testid, placeholder, value)| {
                (*testid, input_state(placeholder, value, window, cx))
            })
            .collect();
        let tag_input = input_state("Add a host", "", window, cx);
        let area = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(false)
                .placeholder("Notes")
        });
        let area_invalid = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(false)
                .placeholder("Notes")
        });
        let area_readonly = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(false)
                .placeholder("Notes")
        });
        let area_cell = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(false)
                .default_value("cell value")
        });
        let date = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
        let select = cx.new(|cx| {
            SelectState::new(
                ["main", "develop", "release"]
                    .map(|name| Choice(name.into()))
                    .to_vec(),
                Some(IndexPath::default()),
                window,
                cx,
            )
        });
        let picks =
            cx.new(|cx| SelectState::new(gallery_picks(), Some(IndexPath::default()), window, cx));
        let inline = cx.new(|cx| {
            InlineEdit::new(
                "gallery-inline-edit",
                "Task name",
                "Write the plan",
                |_, _, _| Task::ready(Ok(())),
                |_, _| {},
                window,
                cx,
            )
        });
        cx.subscribe_in(
            &tag_input,
            window,
            |this: &mut Self, state, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::PressEnter { .. }) {
                    return;
                }
                let tag = SharedString::from(state.read(cx).value().trim().to_owned());
                if !tag.is_empty() && !this.tags.contains(&tag) {
                    this.tags.push(tag);
                    state.update(cx, |state, cx| state.set_value("", window, cx));
                    cx.notify();
                }
            },
        )
        .detach();
        Self {
            inputs,
            area,
            area_invalid,
            area_readonly,
            area_cell,
            date,
            tag_input,
            select,
            picks,
            inline,
            tags: vec!["github.com".into(), "crates.io".into()],
            checked: true,
            switched: true,
            radio: Some(0),
            toggled: vec!["list".into()],
            visible: false,
            dirty: true,
        }
    }

    /// A handler that changes the gallery and redraws it.
    fn change(this: &Entity<Self>, f: fn(&mut Self)) -> impl Fn(&mut Window, &mut App) + 'static {
        let this = this.clone();
        move |_, cx| {
            this.update(cx, |gallery, cx| {
                f(gallery);
                cx.notify();
            });
        }
    }
}

fn gallery_picks() -> Vec<Pick> {
    [("main", false), ("release", true)]
        .map(|(name, disabled)| Pick {
            value: name.into(),
            label: name.into(),
            disabled,
        })
        .to_vec()
}

fn items() -> Vec<ToggleItem> {
    ["list", "grid", "board"]
        .map(|value| ToggleItem {
            value: value.into(),
            label: value.into(),
            icon: None,
        })
        .to_vec()
}

fn row(items: Vec<AnyElement>) -> Vec<AnyElement> {
    items
        .into_iter()
        .map(|item| div().w(px(240.0)).child(item).into_any_element())
        .collect()
}

impl FormsGallery {
    fn inputs(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_5))
            .child(section(
                "form_input: sizes, states",
                row(vec![
                    form_input("input-lg", self.state("input-lg"))
                        .label("Large")
                        .into_any_element(),
                    form_input("input-kira", self.state("input-kira"))
                        .size(InputSize::Kira)
                        .label("Kira")
                        .into_any_element(),
                    form_input("input-fluid", self.state("input-fluid"))
                        .size(InputSize::Fluid)
                        .label("Fluid")
                        .into_any_element(),
                    form_input("input-touch", self.state("input-touch"))
                        .size(InputSize::Touch)
                        .label("Touch")
                        .into_any_element(),
                    form_input("input-inline", self.state("input-inline"))
                        .appearance(InputAppearance::Inline)
                        .label("Inline")
                        .into_any_element(),
                    form_input("input-invalid", self.state("input-invalid"))
                        .invalid(true)
                        .label("Invalid")
                        .into_any_element(),
                    form_input("input-disabled", self.state("input-disabled"))
                        .disabled(true)
                        .label("Disabled")
                        .into_any_element(),
                    form_input("input-readonly", self.state("input-readonly"))
                        .readonly(true)
                        .label("Read only")
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "form_textarea",
                row(vec![
                    form_textarea("textarea", &self.area)
                        .label("Notes")
                        .into_any_element(),
                    form_textarea("textarea-invalid", &self.area_invalid)
                        .invalid(true)
                        .label("Notes")
                        .into_any_element(),
                    form_textarea("textarea-readonly", &self.area_readonly)
                        .readonly(true)
                        .label("Read only notes")
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "section_heading, field_legend, tint_layer",
                row(vec![
                    section_heading("Repositories").into_any_element(),
                    field_legend("Connection").into_any_element(),
                    div()
                        .relative()
                        .child(
                            form_input("input-tinted", self.state("input-tinted")).label("Tinted"),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .child(tint_layer(
                                    self.state("input-tinted").clone(),
                                    vec![Tint {
                                        range: 0..4,
                                        colour: colours::SELECT.hsla(),
                                        part: "gallery-tint",
                                    }],
                                )),
                        )
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "field, error_text",
                row(vec![
                    field("Name")
                        .required(true)
                        .description("Shown in the tab.")
                        .child(form_input("field-input", self.state("field-input")).label("Name"))
                        .into_any_element(),
                    field("Name")
                        .error("Already taken.")
                        .error("Too long.")
                        .child(
                            form_input("field-invalid", self.state("field-invalid"))
                                .invalid(true)
                                .label("Name"),
                        )
                        .into_any_element(),
                    field("Horizontal")
                        .orientation(Orientation::Horizontal)
                        .child(form_switch("field-switch", "Horizontal").checked(true))
                        .into_any_element(),
                    field("Responsive")
                        .orientation(Orientation::Responsive)
                        .child(
                            form_input("field-responsive", self.state("field-responsive"))
                                .label("Responsive"),
                        )
                        .into_any_element(),
                    field("Narrow")
                        .orientation(Orientation::Responsive)
                        .narrow(true)
                        .child(
                            form_input("field-narrow", self.state("field-narrow")).label("Narrow"),
                        )
                        .into_any_element(),
                    field("Column")
                        .label_column(Width::W20.px().into())
                        .child(form_switch("field-column", "Column").checked(true))
                        .into_any_element(),
                    field("Top")
                        .label_column(Width::W20.px().into())
                        .label_top()
                        .child(text(
                            "A value of several lines, its label on the first one.",
                        ))
                        .into_any_element(),
                    error_text(["Couldn’t save."])
                        .map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                ]),
            ))
    }

    fn groups(&self, this: &Entity<Self>, cx: &App) -> impl IntoElement {
        let focus = |testid: &str| {
            self.state(testid)
                .read(cx)
                .presentation()
                .focus_handle()
                .clone()
        };
        let inner = |testid: &'static str, disabled: bool| {
            form_input(testid, self.state(testid))
                .appearance(InputAppearance::Inline)
                .disabled(disabled)
                .label("Amount")
        };
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_5))
            .child(section(
                "input_group",
                row(vec![
                    input_group("group")
                        .addon(Align::InlineStart, icon("search").size(lengths::T_LG))
                        .control(inner("group-input", false), &focus("group-input"))
                        .addon(Align::InlineEnd, text("EUR"))
                        .into_any_element(),
                    input_group("group-invalid")
                        .invalid(true)
                        .control(
                            inner("group-invalid-input", false),
                            &focus("group-invalid-input"),
                        )
                        .into_any_element(),
                    input_group("group-disabled")
                        .disabled(true)
                        .control(
                            inner("group-disabled-input", true),
                            &focus("group-disabled-input"),
                        )
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "search_field",
                row(vec![
                    search_field("search", self.state("search"), "Search", "Clear search")
                        .shortcut("Cmd+F")
                        .into_any_element(),
                    search_field(
                        "search-filled",
                        self.state("search-filled"),
                        "Filter",
                        "Clear filter",
                    )
                    .size(InputSize::Kira)
                    .into_any_element(),
                ]),
            ))
            .child(section(
                "secret_input, number_stepper",
                row(vec![
                    secret_input("secret", self.state("secret"), "Reveal")
                        .visible(self.visible)
                        .on_toggle(Self::change(this, |g| g.visible = !g.visible))
                        .label("Token")
                        .into_any_element(),
                    secret_input("secret-saved", self.state("secret-saved"), "Reveal")
                        .revealable(false)
                        .label("Saved token")
                        .into_any_element(),
                    number_stepper("number", self.state("number"))
                        .label("Count")
                        .into_any_element(),
                    number_stepper("number-disabled", self.state("number-disabled"))
                        .disabled(true)
                        .label("Disabled count")
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "form_select",
                row(vec![
                    form_select(
                        "select",
                        &self.select,
                        "Branch",
                        SelectSize::KiraLg,
                        false,
                        false,
                        &[],
                    )
                    .into_any_element(),
                    form_select(
                        "select-kira",
                        &self.select,
                        "Branch",
                        SelectSize::Kira,
                        true,
                        false,
                        &[],
                    )
                    .into_any_element(),
                    form_select(
                        "select-disabled",
                        &self.select,
                        "Branch",
                        SelectSize::KiraLg,
                        false,
                        true,
                        &[],
                    )
                    .into_any_element(),
                ]),
            ))
    }

    fn choices(&self, this: &Entity<Self>, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (check, switch, radio) = (this.clone(), this.clone(), this.clone());
        let (single, multi, tags) = (this.clone(), this.clone(), this.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_5))
            .child(section(
                "form_checkbox, form_switch, form_radio_group",
                vec![
                    form_checkbox("check", "Checked")
                        .checked(self.checked)
                        .on_change(move |on, _, cx| {
                            check.update(cx, |g, cx| {
                                g.checked = on;
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                    form_checkbox("check-off", "Unchecked").into_any_element(),
                    form_checkbox("check-mixed", "Mixed")
                        .indeterminate(true)
                        .into_any_element(),
                    form_checkbox("check-disabled", "Disabled")
                        .disabled(true)
                        .into_any_element(),
                    form_checkbox("check-muted", "Muted")
                        .field_label()
                        .into_any_element(),
                    form_checkbox("check-invalid", "Invalid")
                        .invalid(true)
                        .into_any_element(),
                    form_switch("switch", "On")
                        .checked(self.switched)
                        .on_change(move |on, _, cx| {
                            switch.update(cx, |g, cx| {
                                g.switched = on;
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                    form_switch("switch-off", "Off").into_any_element(),
                    form_switch("switch-disabled", "Disabled")
                        .disabled(true)
                        .into_any_element(),
                    form_radio("radio-single", "Single", true).into_any_element(),
                    form_radio_group("radio", ["One", "Two", "Three"], self.radio)
                        .on_change(move |index, _, cx| {
                            radio.update(cx, |g, cx| {
                                g.radio = Some(index);
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                    form_radio_group("radio-disabled", ["Alpha", "Beta"], Some(1))
                        .horizontal(true)
                        .disabled(true)
                        .into_any_element(),
                ],
            ))
            .child(section(
                "toggle_button, toggle_group",
                vec![
                    toggle_button(
                        ToggleSpec {
                            testid: "toggle-off".into(),
                            label: "Off".into(),
                            glyph: None,
                            pressed: false,
                            variant: ToggleVariant::Default,
                            size: ToggleSize::Default,
                            on_press: None,
                        },
                        window,
                        cx,
                    )
                    .into_any_element(),
                    toggle_button(
                        ToggleSpec {
                            testid: "toggle-on".into(),
                            label: "On".into(),
                            glyph: None,
                            pressed: true,
                            variant: ToggleVariant::Outline,
                            size: ToggleSize::Sm,
                            on_press: None,
                        },
                        window,
                        cx,
                    )
                    .into_any_element(),
                    toggle_group("toggles", items(), self.toggled.clone())
                        .size(ToggleSize::Kira)
                        .on_change(move |next, _, cx| {
                            single.update(cx, |g, cx| {
                                g.toggled = next;
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                    single_pick("toggles-single", items(), "list", |_, _, _| {}).into_any_element(),
                    toggle_group("toggles-multi", items(), self.toggled.clone())
                        .multiple(true)
                        .variant(ToggleVariant::Outline)
                        .size(ToggleSize::KiraLg)
                        .on_change(move |next, _, cx| {
                            multi.update(cx, |g, cx| {
                                g.toggled = next;
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                ],
            ))
            .child(section(
                "tags_input",
                row(vec![
                    tags_input(
                        "tags",
                        self.tags.clone(),
                        form_input("tags-input", &self.tag_input)
                            .appearance(InputAppearance::Inline)
                            .label("Add a host"),
                        "Remove",
                    )
                    .on_remove(move |index, _, cx| {
                        tags.update(cx, |g, cx| {
                            g.tags.remove(index);
                            cx.notify();
                        });
                    })
                    .into_any_element(),
                    tags_input("tags-invalid", ["bad host"], div(), "Remove")
                        .invalid(true)
                        .into_any_element(),
                ]),
            ))
    }
}

impl Render for FormsGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sync_placeholder(self.state("input-lg"), "Name".into(), window, cx);
        let this = cx.entity();
        let bar = |testid: &'static str| {
            div()
                .w(px(360.0))
                .child(save_bar(testid, "Discard", "Save"))
        };
        super::page()
            .flex_col()
            .child(self.inputs())
            .child(self.groups(&this, cx))
            .child(self.choices(&this, window, cx))
            .child(section(
                "inline_edit",
                row(vec![self.inline.clone().into_any_element()]),
            ))
            .child(section(
                "save_bar",
                vec![
                    div()
                        .w(px(360.0))
                        .child(
                            save_bar("dirty", "Discard", "Save")
                                .dirty(self.dirty)
                                .shortcut("Cmd+S")
                                .on_discard(Self::change(&this, |g| g.dirty = false))
                                .child(text("Unsaved changes")),
                        )
                        .into_any_element(),
                    bar("clean").into_any_element(),
                    div()
                        .w(px(360.0))
                        .child(
                            save_bar("saving", "Discard", "Save")
                                .dirty(true)
                                .saving(true),
                        )
                        .into_any_element(),
                ],
            ))
            .child(section(
                "field: changed; toggle_group: icon only",
                row(vec![
                    field("Page size")
                        .changed("Changed")
                        .child(text("200 rows"))
                        .into_any_element(),
                    toggle_group(
                        "toggles-icon",
                        [("list", "list-flat"), ("tree", "list-tree")]
                            .map(|(value, icon)| ToggleItem {
                                value: value.into(),
                                label: value.into(),
                                icon: Some(icon.into()),
                            })
                            .to_vec(),
                        vec!["list".into()],
                    )
                    .icon_only()
                    .variant(ToggleVariant::Outline)
                    .size(ToggleSize::Kira)
                    .into_any_element(),
                    icon_switch(
                        "toggles-views",
                        ["list", "tree"]
                            .map(|value| ToggleItem {
                                value: value.into(),
                                label: value.into(),
                                icon: None,
                            })
                            .to_vec(),
                        ["list-flat", "list-tree"],
                        false,
                        |_, _, _| {},
                    )
                    .into_any_element(),
                ]),
            ))
            .child(section(
                "date_field, cell_textarea",
                row(vec![
                    date_field(&self.date, "%Y-%m-%d", "YYYY-MM-DD").into_any_element(),
                    div()
                        .tall(Height::Row)
                        .child(cell_textarea("textarea-cell", &self.area_cell))
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "pick_select",
                row(vec![
                    pick_select("pick", &self.picks, "Branch", &gallery_picks(), cx)
                        .fit(Fit::Wide(Width::W40))
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "pair_wrapping",
                row(vec![
                    pair_wrapping(
                        self.state("input-pair"),
                        form_input("input-pair", self.state("input-pair")).label("Paired"),
                    )
                    .into_any_element(),
                ]),
            ))
    }
}
