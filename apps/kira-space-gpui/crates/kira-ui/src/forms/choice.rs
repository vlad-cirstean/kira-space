//! Choice controls: checkbox, radio group, switch, toggles, tags and select.
//!
//! Checkbox, radio, switch and select come from gpui-component. What it lacks: the invalid border,
//! pressed toggles and toggle groups, and the tag chips of a tags input.

use std::rc::Rc;

use gpui::InteractiveElement as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Entity, FontWeight, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::Disableable as _;
use gpui_component::checkbox::Checkbox;
use gpui_component::radio::{Radio, RadioGroup};
use gpui_component::select::{Select, SelectState};
use gpui_component::switch::Switch;

use crate::controls::{DISABLED_ALPHA, Press, focus_for, pressable, tint};
use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::style::{FocusRing as _, KiraStyle as _, TextSize, faded};
use crate::tokens::{colours, lengths};

/// Runs with the new state of a control.
pub type Change = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Runs with the index of the item acted on.
type AtIndex = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Runs with the values selected after a press.
type Selection = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App)>;

/// Draws `el` with the error border of an invalid control around it.
fn invalid_frame(el: impl IntoElement, invalid: bool) -> gpui::Div {
    div()
        .radius_sm()
        .border_1()
        .border_color(if invalid {
            colours::ERROR.hsla()
        } else {
            gpui::transparent_black()
        })
        .child(el)
}

#[derive(IntoElement)]
pub struct FormCheckbox {
    testid: SharedString,
    label: SharedString,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    invalid: bool,
    on_change: Option<Change>,
}

pub fn form_checkbox(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> FormCheckbox {
    FormCheckbox {
        testid: testid.into(),
        label: label.into(),
        checked: false,
        indeterminate: false,
        disabled: false,
        invalid: false,
        on_change: None,
    }
}

impl FormCheckbox {
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// The mixed state (`checked="mixed"`).
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    #[must_use]
    pub fn on_change(mut self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

impl gpui::RenderOnce for FormCheckbox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut checkbox = Checkbox::new(self.testid.clone())
            .label(self.label.clone())
            .checked(self.checked)
            .indeterminate(self.indeterminate)
            .disabled(self.disabled);
        if let Some(change) = self.on_change {
            checkbox = checkbox.on_click(move |checked, window, cx| change(*checked, window, cx));
        }
        let frame = invalid_frame(checkbox, self.invalid);
        mark(self.testid, frame)
            .flag("invalid", self.invalid)
            .widget(Widget {
                disabled: self.disabled,
                role: Some(Role::CheckBox),
                label: Some(self.label),
                ..Widget::default()
            })
    }
}

#[derive(IntoElement)]
pub struct FormRadioGroup {
    testid: SharedString,
    options: Vec<SharedString>,
    selected: Option<usize>,
    disabled: bool,
    horizontal: bool,
    on_change: Option<AtIndex>,
}

/// One choice of `options` (their labels) at a time.
pub fn form_radio_group(
    testid: impl Into<SharedString>,
    options: impl IntoIterator<Item = impl Into<SharedString>>,
    selected: Option<usize>,
) -> FormRadioGroup {
    FormRadioGroup {
        testid: testid.into(),
        options: options.into_iter().map(Into::into).collect(),
        selected,
        disabled: false,
        horizontal: false,
        on_change: None,
    }
}

impl FormRadioGroup {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    #[must_use]
    pub fn on_change(mut self, change: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

impl gpui::RenderOnce for FormRadioGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut group = if self.horizontal {
            RadioGroup::horizontal(self.testid.clone())
        } else {
            RadioGroup::vertical(self.testid.clone())
        }
        .selected_index(self.selected)
        .disabled(self.disabled)
        .children(
            self.options
                .iter()
                .map(|label| Radio::new(label.clone()).label(label.clone())),
        );
        if let Some(change) = self.on_change {
            group = group.on_click(move |index, window, cx| change(*index, window, cx));
        }
        mark(self.testid, group).widget(Widget {
            disabled: self.disabled,
            role: Some(Role::RadioGroup),
            ..Widget::default()
        })
    }
}

#[derive(IntoElement)]
pub struct FormSwitch {
    testid: SharedString,
    label: SharedString,
    checked: bool,
    disabled: bool,
    on_change: Option<Change>,
}

pub fn form_switch(testid: impl Into<SharedString>, label: impl Into<SharedString>) -> FormSwitch {
    FormSwitch {
        testid: testid.into(),
        label: label.into(),
        checked: false,
        disabled: false,
        on_change: None,
    }
}

impl FormSwitch {
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_change(mut self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

impl gpui::RenderOnce for FormSwitch {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut switch = Switch::new(self.testid.clone())
            .accessibility_label(self.label.clone())
            .checked(self.checked)
            .disabled(self.disabled);
        if let Some(change) = self.on_change {
            switch = switch.on_click(move |checked, window, cx| change(*checked, window, cx));
        }
        mark(self.testid, switch).widget(Widget {
            disabled: self.disabled,
            role: Some(Role::Switch),
            label: Some(self.label),
            ..Widget::default()
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleVariant {
    #[default]
    Default,
    Outline,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleSize {
    #[default]
    Default,
    Sm,
    Lg,
    Kira,
    KiraLg,
}

impl ToggleSize {
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
            Self::Lg => "lg",
            Self::Kira => "kira",
            Self::KiraLg => "kira-lg",
        }
    }

    /// Height and minimum width.
    fn extent(self) -> f32 {
        match self {
            Self::Default => lengths::H_MD + 6.0,
            Self::Sm => lengths::ROW_HEIGHT,
            Self::Lg => lengths::H_MD + 10.0,
            Self::Kira => lengths::CONTROL_H,
            Self::KiraLg => lengths::CONTROL_H_LG,
        }
    }
}

/// One toggle of a group, or alone.
pub struct ToggleSpec {
    pub testid: SharedString,
    pub label: SharedString,
    pub glyph: Option<SharedString>,
    pub pressed: bool,
    pub variant: ToggleVariant,
    pub size: ToggleSize,
    pub on_press: Option<Press>,
}

/// A toggle: pressed fills with the selection colour.
pub fn toggle_button(spec: ToggleSpec, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let ToggleSpec {
        testid,
        label,
        glyph,
        pressed,
        variant,
        size,
        on_press,
    } = spec;
    let focus = focus_for(&testid, window, cx);
    let extent = size.extent();
    let el = pressable(testid.clone(), &focus, false, on_press)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(lengths::S_2))
        .h(px(extent))
        .min_w(px(extent))
        .px(px(lengths::S_4))
        .radius_sm()
        .border_1()
        .border_color(if variant == ToggleVariant::Outline {
            colours::BORDER.hsla()
        } else {
            gpui::transparent_black()
        })
        .text_scale(TextSize::Md)
        .font_weight(FontWeight::MEDIUM)
        .cursor_default()
        .focus_ring()
        .when(pressed, |el| {
            el.bg(colours::SELECT.hsla()).text_color(colours::FG.hsla())
        })
        .when(!pressed, |el| {
            el.text_color(colours::FG_MUTED.hsla())
                .hover(|style| style.text_color(colours::FG.hsla()))
        })
        .when_some(glyph, |el, glyph| el.child(icon(glyph).size(lengths::T_LG)))
        .child(text(label));
    mark(testid, el)
        .variant(match variant {
            ToggleVariant::Default => "default",
            ToggleVariant::Outline => "outline",
        })
        .data("size", size.name())
        .flag("pressed", pressed)
        .focus(&focus)
}

/// An item of a toggle group: its value, label and optional codicon.
#[derive(Clone)]
pub struct ToggleItem {
    pub value: SharedString,
    pub label: SharedString,
    pub icon: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct ToggleGroup {
    testid: SharedString,
    items: Vec<ToggleItem>,
    selected: Vec<SharedString>,
    multiple: bool,
    variant: ToggleVariant,
    size: ToggleSize,
    on_change: Option<Selection>,
}

/// A row of toggles that share one selection: one value, or several with `multiple`.
pub fn toggle_group(
    testid: impl Into<SharedString>,
    items: Vec<ToggleItem>,
    selected: Vec<SharedString>,
) -> ToggleGroup {
    ToggleGroup {
        testid: testid.into(),
        items,
        selected,
        multiple: false,
        variant: ToggleVariant::Default,
        size: ToggleSize::Default,
        on_change: None,
    }
}

impl ToggleGroup {
    #[must_use]
    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    #[must_use]
    pub fn variant(mut self, variant: ToggleVariant) -> Self {
        self.variant = variant;
        self
    }

    #[must_use]
    pub fn size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn on_change(
        mut self,
        change: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

/// The selection after `value` is pressed.
pub(crate) fn toggled(
    selected: &[SharedString],
    value: &SharedString,
    multiple: bool,
) -> Vec<SharedString> {
    let on = selected.contains(value);
    match (multiple, on) {
        (true, true) => selected.iter().filter(|v| *v != value).cloned().collect(),
        (true, false) => selected.iter().cloned().chain([value.clone()]).collect(),
        (false, true) => Vec::new(),
        (false, false) => vec![value.clone()],
    }
}

impl gpui::RenderOnce for ToggleGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len();
        let buttons: Vec<AnyElement> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let press: Option<Press> = self.on_change.clone().map(|change| {
                    let (selected, value, multiple) =
                        (self.selected.clone(), item.value.clone(), self.multiple);
                    Rc::new(move |w: &mut Window, c: &mut App| {
                        change(toggled(&selected, &value, multiple), w, c);
                    }) as Press
                });
                let button = toggle_button(
                    ToggleSpec {
                        testid: format!("{}-{}", self.testid, item.value).into(),
                        label: item.label.clone(),
                        glyph: item.icon.clone(),
                        pressed: self.selected.contains(&item.value),
                        variant: self.variant,
                        size: self.size,
                        on_press: press,
                    },
                    window,
                    cx,
                );
                // Joined buttons keep only the outer corners round.
                div()
                    .when(index > 0, |el| el.rounded_l_none())
                    .when(index + 1 < count, |el| el.rounded_r_none())
                    .child(button)
                    .into_any_element()
            })
            .collect();
        mark(self.testid, div().flex().items_center().children(buttons))
            .flag("multiple", self.multiple)
    }
}

#[derive(IntoElement)]
pub struct TagsInput {
    testid: SharedString,
    tags: Vec<SharedString>,
    input: AnyElement,
    invalid: bool,
    disabled: bool,
    remove_label: SharedString,
    on_remove: Option<AtIndex>,
}

/// Tag chips followed by the input that adds one: `input` is a borderless text control, and its
/// owner adds a tag on Enter.
pub fn tags_input(
    testid: impl Into<SharedString>,
    tags: impl IntoIterator<Item = impl Into<SharedString>>,
    input: impl IntoElement,
    remove_label: impl Into<SharedString>,
) -> TagsInput {
    TagsInput {
        testid: testid.into(),
        tags: tags.into_iter().map(Into::into).collect(),
        input: input.into_any_element(),
        invalid: false,
        disabled: false,
        remove_label: remove_label.into(),
        on_remove: None,
    }
}

impl TagsInput {
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_remove(mut self, remove: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(Rc::new(remove));
        self
    }
}

impl gpui::RenderOnce for TagsInput {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let chips = self.tags.iter().enumerate().map(|(index, tag)| {
            let remove = self.on_remove.clone();
            let chip = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .px(px(lengths::S_3))
                .radius_sm()
                .border_1()
                .border_color(colours::BORDER.hsla())
                .bg(tint(colours::FG, 0.1))
                .font_family(crate::controls::DATA_FONT)
                .text_scale(TextSize::Sm)
                .child(text(tag.clone()))
                .child(
                    crate::controls::action_button(format!("{}-remove-{index}", self.testid))
                        .variant(crate::controls::ButtonVariant::Ghost)
                        .size(crate::controls::ButtonSize::Inline)
                        .icon("close")
                        .label(self.remove_label.clone())
                        .disabled(self.disabled)
                        .when_some(remove, |button, remove| {
                            button.on_press(move |w, c| remove(index, w, c))
                        }),
                );
            mark("tags-input-item", chip)
        });
        let el = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(lengths::S_2))
            .w_full()
            .min_h(px(lengths::CONTROL_H_LG))
            .px(px(lengths::S_3))
            .py(px(lengths::S_1))
            .radius_sm()
            .border_1()
            .border_color(if self.invalid {
                colours::ERROR.hsla()
            } else {
                colours::BORDER.hsla()
            })
            .bg(colours::BG_INPUT.hsla())
            .text_scale(TextSize::Md)
            .children(chips)
            .child(div().flex_1().min_w(px(64.0)).child(self.input));
        let el = if self.disabled {
            faded(el, DISABLED_ALPHA).into_any_element()
        } else {
            el.into_any_element()
        };
        mark(self.testid, el).flag("invalid", self.invalid)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SelectSize {
    Kira,
    #[default]
    KiraLg,
}

/// A select that opens a list of choices. gpui-component draws the list and keys; the box here
/// carries the token border, height and invalid state.
pub fn form_select<D>(
    testid: impl Into<SharedString>,
    state: &Entity<SelectState<D>>,
    label: impl Into<SharedString>,
    size: SelectSize,
    invalid: bool,
    disabled: bool,
) -> impl IntoElement
where
    D: gpui_component::searchable_list::SearchableListDelegate + 'static,
    <D::Item as gpui_component::searchable_list::SearchableListItem>::Value: PartialEq + Clone,
{
    let testid = testid.into();
    let label = label.into();
    let select = Select::new(state)
        .appearance(false)
        .accessibility_label(label.clone())
        .disabled(disabled);
    let el = div()
        .flex()
        .items_center()
        .w_full()
        .px(px(lengths::S_3))
        .radius_sm()
        .border_1()
        .border_color(if invalid {
            colours::ERROR.hsla()
        } else {
            colours::BORDER.hsla()
        })
        .bg(colours::BG_INPUT.hsla())
        .text_scale(TextSize::Md)
        .when(size == SelectSize::Kira, |el| el.control_height())
        .when(size == SelectSize::KiraLg, |el| el.control_height_lg())
        .child(select);
    let el = if disabled {
        faded(el, DISABLED_ALPHA).into_any_element()
    } else {
        el.into_any_element()
    };
    mark(testid, el).flag("invalid", invalid).widget(Widget {
        disabled,
        role: Some(Role::ComboBox),
        label: Some(label),
        ..Widget::default()
    })
}
