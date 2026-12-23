//! Gallery page of the `forms` family: every widget in every state.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div, px,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputState, TextareaState};
use gpui_component::select::SelectState;

use super::controls::section;
use crate::forms::{
    Align, InlineEdit, InputAppearance, InputSize, Orientation, SelectSize, ToggleItem, ToggleSize,
    ToggleSpec, ToggleVariant, error_text, field, form_checkbox, form_input, form_radio_group,
    form_select, form_switch, form_textarea, input_group, number_stepper, save_bar, search_field,
    secret_input, tags_input, toggle_button, toggle_group,
};
use crate::icon::icon;
use crate::mark::text;
use crate::tokens::{colours, lengths};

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
    "form_checkbox",
    "form_radio_group",
    "form_switch",
    "toggle_button",
    "toggle_group",
    "tags_input",
    "inline_edit",
    "save_bar",
    "error_text",
];

pub struct FormsGallery {
    text: Entity<InputState>,
    filled: Entity<InputState>,
    area: Entity<TextareaState>,
    search: Entity<InputState>,
    secret: Entity<InputState>,
    number: Entity<InputState>,
    tag_input: Entity<InputState>,
    group_input: Entity<InputState>,
    select: Entity<SelectState<Vec<SharedString>>>,
    inline: Entity<InlineEdit>,
    tags: Vec<SharedString>,
    checked: bool,
    switched: bool,
    radio: Option<usize>,
    toggled: Vec<SharedString>,
    visible: bool,
    dirty: bool,
}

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
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = input_state("Name", "", window, cx);
        let filled = input_state("Name", "kira-space", window, cx);
        let search = input_state("Search", "", window, cx);
        let secret = input_state("Token", "s3cret", window, cx);
        let number = input_state("Count", "12", window, cx);
        let tag_input = input_state("Add a host", "", window, cx);
        let group_input = input_state("Amount", "", window, cx);
        let area = cx.new(|cx| TextareaState::new(window, cx).placeholder("Notes"));
        let select = cx.new(|cx| {
            SelectState::new(
                vec![
                    SharedString::from("main"),
                    "develop".into(),
                    "release".into(),
                ],
                Some(IndexPath::default()),
                window,
                cx,
            )
        });
        let inline = cx.new(|cx| {
            InlineEdit::new(
                "gallery-inline-edit",
                "Task name",
                "Write the plan",
                |_, _, _| Ok(()),
                |_, _| {},
                window,
                cx,
            )
        });
        Self {
            text,
            filled,
            area,
            search,
            secret,
            number,
            tag_input,
            group_input,
            select,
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
                    form_input("input-lg", &self.text)
                        .label("Large")
                        .into_any_element(),
                    form_input("input-kira", &self.filled)
                        .size(InputSize::Kira)
                        .label("Kira")
                        .into_any_element(),
                    form_input("input-fluid", &self.filled)
                        .size(InputSize::Fluid)
                        .label("Fluid")
                        .into_any_element(),
                    form_input("input-touch", &self.filled)
                        .size(InputSize::Touch)
                        .label("Touch")
                        .into_any_element(),
                    form_input("input-inline", &self.filled)
                        .appearance(InputAppearance::Inline)
                        .label("Inline")
                        .into_any_element(),
                    form_input("input-invalid", &self.filled)
                        .invalid(true)
                        .label("Invalid")
                        .into_any_element(),
                    form_input("input-disabled", &self.filled)
                        .disabled(true)
                        .label("Disabled")
                        .into_any_element(),
                    form_input("input-readonly", &self.filled)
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
                    form_textarea("textarea-invalid", &self.area)
                        .invalid(true)
                        .label("Notes")
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "field, error_text",
                row(vec![
                    field("Name")
                        .required(true)
                        .description("Shown in the tab.")
                        .child(form_input("field-input", &self.text).label("Name"))
                        .into_any_element(),
                    field("Name")
                        .error("Already taken.")
                        .error("Too long.")
                        .child(
                            form_input("field-invalid", &self.filled)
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
                        .child(form_input("field-responsive", &self.filled).label("Responsive"))
                        .into_any_element(),
                    field("Narrow")
                        .orientation(Orientation::Responsive)
                        .narrow(true)
                        .child(form_input("field-narrow", &self.filled).label("Narrow"))
                        .into_any_element(),
                    error_text(["Couldn’t save."])
                        .map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                ]),
            ))
    }

    fn groups(&self, this: &Entity<Self>, cx: &App) -> impl IntoElement {
        let focus = self
            .group_input
            .read(cx)
            .presentation()
            .focus_handle()
            .clone();
        let inner = |testid: &'static str, disabled: bool| {
            form_input(testid, &self.group_input)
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
                        .control(inner("group-input", false), &focus)
                        .addon(Align::InlineEnd, text("EUR"))
                        .into_any_element(),
                    input_group("group-invalid")
                        .invalid(true)
                        .control(inner("group-invalid-input", false), &focus)
                        .into_any_element(),
                    input_group("group-disabled")
                        .disabled(true)
                        .control(inner("group-disabled-input", true), &focus)
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "search_field",
                row(vec![
                    search_field("search", &self.search, "Search", "Clear search")
                        .shortcut("Cmd+F")
                        .into_any_element(),
                    search_field("search-filled", &self.filled, "Filter", "Clear filter")
                        .size(InputSize::Kira)
                        .into_any_element(),
                ]),
            ))
            .child(section(
                "secret_input, number_stepper",
                row(vec![
                    secret_input("secret", &self.secret, "Reveal")
                        .visible(self.visible)
                        .on_toggle(Self::change(this, |g| g.visible = !g.visible))
                        .label("Token")
                        .into_any_element(),
                    secret_input("secret-saved", &self.text, "Reveal")
                        .revealable(false)
                        .label("Saved token")
                        .into_any_element(),
                    number_stepper("number", &self.number)
                        .label("Count")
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
                    )
                    .into_any_element(),
                    form_select(
                        "select-kira",
                        &self.select,
                        "Branch",
                        SelectSize::Kira,
                        true,
                        false,
                    )
                    .into_any_element(),
                    form_select(
                        "select-disabled",
                        &self.select,
                        "Branch",
                        SelectSize::KiraLg,
                        false,
                        true,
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
                    form_radio_group("radio", ["One", "Two", "Three"], self.radio)
                        .on_change(move |index, _, cx| {
                            radio.update(cx, |g, cx| {
                                g.radio = Some(index);
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                    form_radio_group("radio-disabled", ["One", "Two"], Some(1))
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
        let this = cx.entity();
        let bar = |testid: &'static str| {
            div()
                .w(px(360.0))
                .child(save_bar(testid, "Discard", "Save"))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_6))
            .p(px(lengths::S_6))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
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
    }
}
