//! Choice controls: checkbox, radio group, switch, toggles, tags and select.
//!
//! Radio and select come from gpui-component; the checkbox and the switch are drawn here (the
//! switch over its headless base) with the web's toggle colours. Also here: the invalid border,
//! pressed toggles and toggle groups, and the tag chips of a tags input.

use crate::overlay::DelayedTooltip as _;
use std::rc::Rc;

use gpui::InteractiveElement as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, Hsla, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use gpui::{FocusHandle, KeyDownEvent, Toggled};
use gpui_base::{Switch, SwitchThumb, SwitchTrack};
use gpui_component::IconName;
use gpui_component::select::{Select, SelectState};

use crate::controls::{
    BadgeVariant, DISABLED_ALPHA, Face, FaceKind, Faced as _, Press, badge, chip, focus_for,
    pressable, radio_press, segment, tint,
};
use crate::forms::framed;
use crate::forms::input::frame;
use crate::icon::icon;
use crate::layout::column;
use crate::mark::{Widget, mark, selectable, text};
use crate::overlay::{tooltip_card, tooltip_of};
use crate::scale::{HAIRLINE, IconSize, SWITCH_RING, Space};
use crate::setters::{Fit, fit_method, fitted};
use crate::style::{KiraStyle as _, TextSize, faded, sr_only, unpainted};
use crate::tokens::{colours, lengths};

/// Runs with the new state of a control.
pub type Change = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Runs with the index of the item acted on.
type AtIndex = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Runs with the values selected after a press.
type Selection = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App)>;

/// Draws `el` as the square of a checkbox.
fn boxed<E: Styled + ParentElement>(el: E, on: bool, edge: Hsla, glyph: Option<&'static str>) -> E {
    let el = el
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(lengths::CONTROL_INLINE_H))
        .radius_sm()
        .border_1()
        .border_color(edge)
        .bg(if on {
            colours::TOGGLE_ON.hsla()
        } else {
            colours::BG_INPUT.hsla()
        });
    match glyph {
        Some(glyph) => el
            .text_color(colours::TOGGLE_MARK.hsla())
            .child(icon(glyph).size(10.0).unmarked()),
        None => el,
    }
}

/// The square of a checkbox that is no control of its own: the row around it takes the press.
pub(crate) fn check_square(state: Toggled) -> Div {
    let glyph = match state {
        Toggled::True => Some("check"),
        Toggled::Mixed => Some("remove"),
        Toggled::False => None,
    };
    let edge = if glyph.is_some() {
        colours::TOGGLE_ON_EDGE.hsla()
    } else {
        colours::TOGGLE_OFF_EDGE.hsla()
    };
    boxed(div(), glyph.is_some(), edge, glyph)
}

/// Builder methods every on/off control has.
macro_rules! toggle_methods {
    () => {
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
    };
}

#[derive(IntoElement)]
pub struct FormCheckbox {
    testid: SharedString,
    label: SharedString,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    invalid: bool,
    bare: bool,
    secondary: bool,
    plain: bool,
    field_label: bool,
    code: Option<SharedString>,
    /// The line under the label and its test id.
    description: Option<(SharedString, SharedString)>,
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
        bare: false,
        secondary: false,
        plain: false,
        field_label: false,
        code: None,
        description: None,
        on_change: None,
    }
}

/// A checkbox writing its new state into the view.
pub fn view_checkbox<V: 'static>(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    cx: &Context<V>,
    set: impl Fn(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
) -> FormCheckbox {
    let view = cx.weak_entity();
    form_checkbox(testid, label)
        .checked(checked)
        .on_change(move |checked, window, cx| {
            view.update(cx, |view, cx| set(view, checked, window, cx))
                .ok();
        })
}

impl FormCheckbox {
    /// Draws the box alone; the label stays its accessible name.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    toggle_methods!();

    /// A small muted label, as a row's second option is set.
    #[must_use]
    pub fn secondary(mut self) -> Self {
        self.secondary = true;
        self
    }

    /// A label in the normal weight, close to its box.
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// The web's `FieldLabel` beside its box: muted, medium, close to the box.
    #[must_use]
    pub fn field_label(mut self) -> Self {
        self.field_label = true;
        self
    }

    /// The part of the label the web wraps in `<code class="font-data">`, set apart as there.
    #[must_use]
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A muted line under the label, the web's `FieldContent`; `testid` marks it.
    #[must_use]
    pub fn description(
        mut self,
        testid: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        self.description = Some((testid.into(), description.into()));
        self
    }

    /// The mixed state (`checked="mixed"`).
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl gpui::RenderOnce for FormCheckbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The wrapper owns focus and the press, so a spec finds one focusable element.
        let focus = focus_for(&self.testid, window, cx);
        let checked = self.checked;
        let press: Option<Press> = self.on_change.clone().map(|change| {
            Rc::new(move |w: &mut Window, c: &mut App| change(!checked, w, c)) as Press
        });
        let glyph = if self.indeterminate {
            Some("remove")
        } else {
            self.checked.then_some("check")
        };
        let on = glyph.is_some();
        let edge = if self.invalid {
            colours::ERROR.hsla()
        } else if on {
            colours::TOGGLE_ON_EDGE.hsla()
        } else {
            colours::TOGGLE_OFF_EDGE.hsla()
        };
        let state = Widget {
            disabled: self.disabled,
            role: Some(Role::CheckBox),
            label: Some(self.label.clone()),
            checked: Some(if self.indeterminate {
                Toggled::Mixed
            } else if self.checked {
                Toggled::True
            } else {
                Toggled::False
            }),
            ..Widget::default()
        };
        let dash = || {
            let dash = div().absolute().top_0().left_0().size_full();
            mark("checkbox-mixed-mark", dash)
        };
        // Its box and label carry the fade, so the face takes no disabled state.
        let face = Face::new(FaceKind::Control).hover(None);
        let el = pressable(self.testid.clone(), &focus, self.disabled, press).face(face);
        // A bare box is the control itself: a frame would take room the web's ring has not.
        if self.bare {
            let el = boxed(el, on, edge, glyph)
                .when(self.disabled, |el| el.opacity(DISABLED_ALPHA))
                .when(self.indeterminate, |el| el.relative().child(dash()));
            return mark(self.testid, el)
                .data("slot", "checkbox")
                .flag("invalid", self.invalid)
                .focus(&focus)
                .widget(state)
                .into_any_element();
        }
        // The web names the box itself; the label beside it only forwards the press.
        let square = mark(self.testid, boxed(div(), on, edge, glyph))
            .data("slot", "checkbox")
            .flag("invalid", self.invalid)
            .focus(&focus)
            .widget(state);
        let label = if self.secondary {
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
        } else {
            div()
                .text_scale(TextSize::Md)
                .line_height(TextSize::Md.size())
                .when(!self.plain, |el| el.font_weight(FontWeight::MEDIUM))
                .when(self.field_label, |el| {
                    el.text_color(colours::FG_MUTED.hsla())
                })
        };
        let split = self.code.as_ref().and_then(|code| {
            let (before, after) = self.label.split_once(code.as_ref())?;
            Some((before, code.clone(), after))
        });
        let label = match split {
            Some((before, code, after)) => label
                .flex()
                .items_center()
                .child(text(SharedString::from(before.to_owned())))
                .child(mark("checkbox-code", div().font_data().child(text(code))).font_data())
                .child(text(SharedString::from(after.to_owned()))),
            None => label.child(text(self.label)),
        };
        let described = self.description.is_some();
        let label = mark("checkbox-label", label);
        let label = match self.description {
            Some((testid, words)) => div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(lengths::S_1))
                .child(label)
                .child(mark(
                    testid,
                    div()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(text(words)),
                ))
                .into_any_element(),
            None => label.into_any_element(),
        };
        let checkbox = div()
            .flex()
            .map(|el| {
                if described {
                    el.items_start()
                } else {
                    el.items_center()
                }
            })
            .gap(px(if self.plain || self.field_label {
                lengths::S_3
            } else {
                lengths::S_4
            }))
            .when(self.disabled && !described, |el| el.opacity(DISABLED_ALPHA))
            .child(
                div()
                    .when(self.disabled && described, |el| el.opacity(DISABLED_ALPHA))
                    .child(square),
            )
            .child(label);
        el.radius_sm()
            .child(checkbox)
            .when(self.indeterminate, |el| el.relative().child(dash()))
            .into_any_element()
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // One mark per option, which gpui-component's group does not give.
        let count = self.options.len();
        let ids: Vec<SharedString> = (0..count)
            .map(|index| format!("{}-option-{index}", self.testid).into())
            .collect();
        let focuses: Vec<FocusHandle> = ids.iter().map(|id| focus_for(id, window, cx)).collect();
        let options = self.options.iter().enumerate().map(|(index, label)| {
            let checked = self.selected == Some(index);
            let press: Option<Press> = self.on_change.clone().map(|change| {
                Rc::new(move |w: &mut Window, c: &mut App| change(index, w, c)) as Press
            });
            let step = self.on_change.clone().map(|change| {
                let focuses = focuses.clone();
                move |event: &KeyDownEvent, w: &mut Window, c: &mut App| {
                    let next = match event.keystroke.key.as_str() {
                        "down" | "right" => (index + 1) % count,
                        "up" | "left" => (index + count - 1) % count,
                        _ => return,
                    };
                    c.stop_propagation();
                    change(next, w, c);
                    focuses[next].focus(w, c);
                }
            });
            let face = Face::new(FaceKind::Control)
                .hover(None)
                .disabled(self.disabled);
            let el = radio_press(ids[index].clone(), &focuses[index], checked, face, press)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .gap(px(lengths::S_4))
                .text_scale(TextSize::Md)
                .font_weight(FontWeight::MEDIUM)
                .when_some(step, |el, step| el.on_key_down(step))
                .child(radio_circle(checked))
                .child(text(label.clone()));
            let el = if self.disabled {
                faded(el, DISABLED_ALPHA).into_any_element()
            } else {
                el.into_any_element()
            };
            mark(ids[index].clone(), el)
                .focus(&focuses[index])
                .widget(Widget {
                    disabled: self.disabled,
                    role: Some(Role::RadioButton),
                    label: Some(label.clone()),
                    checked: Some(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    }),
                    ..Widget::default()
                })
        });
        let group = div()
            .flex()
            .gap(px(lengths::S_5))
            .when(!self.horizontal, |el| el.flex_col())
            .when(self.horizontal, |el| el.flex_row().flex_wrap())
            .children(options);
        mark(self.testid, group).widget(Widget {
            disabled: self.disabled,
            role: Some(Role::RadioGroup),
            ..Widget::default()
        })
    }
}

/// The web radio item: field fill and a dim edge, or the toggle fill, its edge and a bright dot.
fn radio_circle(checked: bool) -> Div {
    let (fill, edge) = if checked {
        (colours::TOGGLE_ON, colours::TOGGLE_ON_EDGE)
    } else {
        (colours::BG_INPUT, colours::TOGGLE_OFF_EDGE)
    };
    let dot = div()
        .size(px(RADIO_DOT))
        .rounded_full()
        .bg(colours::TOGGLE_MARK.hsla());
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(RADIO_SIZE))
        .rounded_full()
        .border_1()
        .border_color(edge.hsla())
        .bg(fill.hsla())
        .when(checked, |el| {
            let indicator = mark("radio-group-indicator", div().child(mark("radio-dot", dot)));
            el.child(indicator.data("slot", "radio-group-indicator"))
        })
}

const RADIO_SIZE: f32 = 14.0;
const RADIO_DOT: f32 = 6.0;

/// One radio standing alone, its name read out and not drawn: a table's "active" column.
#[derive(IntoElement)]
pub struct FormRadio {
    testid: SharedString,
    label: SharedString,
    checked: bool,
    on_press: Option<Press>,
}

pub fn form_radio(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
) -> FormRadio {
    FormRadio {
        testid: testid.into(),
        label: label.into(),
        checked,
        on_press: None,
    }
}

impl FormRadio {
    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

impl gpui::RenderOnce for FormRadio {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(&self.testid, window, cx);
        let toggled = if self.checked {
            Toggled::True
        } else {
            Toggled::False
        };
        let face = Face::new(FaceKind::Control).hover(None);
        let el = radio_press(
            self.testid.clone(),
            &focus,
            self.checked,
            face,
            self.on_press,
        )
        .aria_label(self.label.clone())
        .flex_none()
        .rounded_full()
        .child(radio_circle(self.checked));
        mark(self.testid, el).focus(&focus).widget(Widget {
            role: Some(Role::RadioButton),
            label: Some(self.label),
            checked: Some(toggled),
            ..Widget::default()
        })
    }
}

#[derive(IntoElement)]
pub struct FormSwitch {
    testid: SharedString,
    label: SharedString,
    checked: bool,
    mixed: bool,
    disabled: bool,
    on_change: Option<Change>,
}

pub fn form_switch(testid: impl Into<SharedString>, label: impl Into<SharedString>) -> FormSwitch {
    FormSwitch {
        testid: testid.into(),
        label: label.into(),
        checked: false,
        mixed: false,
        disabled: false,
        on_change: None,
    }
}

impl FormSwitch {
    toggle_methods!();

    /// The switch stands for a group that is partly on: `aria-checked="mixed"`, `data-mixed`.
    #[must_use]
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
}

impl gpui::RenderOnce for FormSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(&self.testid, window, cx);
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        let checked = self.checked;
        let (fill, edge, knob, travel) = if checked {
            (
                colours::TOGGLE_ON,
                colours::TOGGLE_ON_EDGE,
                colours::TOGGLE_MARK,
                SWITCH_ON_X,
            )
        } else {
            (
                colours::BG_INPUT,
                colours::TOGGLE_OFF_EDGE,
                colours::TOGGLE_KNOB,
                SWITCH_OFF_X,
            )
        };
        // A checked switch's edge is as light as the focus grey, so its ring stands outside.
        let outer = ring && checked;
        let edge = if ring && !checked {
            colours::FOCUS
        } else {
            edge
        };
        // Drawn here: gpui-component's switch has no edge and fills the off track with a colour
        // close to the panel's.
        let track = SwitchTrack::new((ElementId::from(self.testid.clone()), "track"))
            .checked(checked)
            .disabled(self.disabled)
            .w(px(SWITCH_W))
            .h(px(SWITCH_H))
            .flex()
            .flex_none()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(edge.hsla())
            .bg(fill.hsla())
            .child(
                mark(
                    "switch-thumb",
                    SwitchThumb::new(checked)
                        .size(px(SWITCH_KNOB))
                        .rounded_full()
                        .ml(px(travel))
                        .bg(knob.hsla()),
                )
                .data("slot", "switch-thumb"),
            );
        let mut switch = Switch::new(self.testid.clone())
            .accessibility_label(self.label.clone())
            .checked(checked)
            .disabled(self.disabled)
            .track_focus(&focus)
            .flex_none()
            .when(self.disabled, |el| el.opacity(DISABLED_ALPHA))
            .child(div().relative().child(track).when(outer, |el| {
                let ring = div()
                    .absolute()
                    .top(px(-SWITCH_RING))
                    .left(px(-SWITCH_RING))
                    .w(px(SWITCH_W + 2.0 * SWITCH_RING))
                    .h(px(SWITCH_H + 2.0 * SWITCH_RING))
                    .rounded_full()
                    .border(px(lengths::BORDER_WIDTH))
                    .border_color(colours::FOCUS.hsla());
                el.child(mark("switch-ring", ring))
            }));
        if let Some(change) = self.on_change {
            switch = switch.on_change(move |next, _, window, cx| change(next, window, cx));
        }
        mark(self.testid, switch)
            .focus(&focus)
            .data("slot", "switch")
            .flag("mixed", self.mixed)
            .widget(Widget {
                disabled: self.disabled,
                checked: Some(if self.mixed {
                    Toggled::Mixed
                } else if checked {
                    Toggled::True
                } else {
                    Toggled::False
                }),
                role: Some(Role::Switch),
                label: Some(self.label),
                ..Widget::default()
            })
    }
}

/// The web switch: `h-3.5 w-6.5`, a `size-2.5` knob moved by `translate-x` inside its edge.
const SWITCH_W: f32 = 26.0;
const SWITCH_H: f32 = 14.0;
const SWITCH_KNOB: f32 = 10.0;
const SWITCH_OFF_X: f32 = 2.0;
const SWITCH_ON_X: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleVariant {
    #[default]
    Default,
    Outline,
    /// A small word tab: no box, the chosen one underlined.
    Text,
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
    joined_toggle(spec, Extras::default(), window, cx)
}

/// [`toggle_button`] under a hover card that says what the toggle does.
pub fn toggle_button_tipped(
    spec: ToggleSpec,
    tip: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let extras = Extras {
        tooltip: Some(tip.into()),
        ..Extras::default()
    };
    joined_toggle(spec, extras, window, cx)
}

/// What a group adds to one of its toggles.
#[derive(Default)]
struct Extras {
    /// Which of the two sides touch a neighbour.
    joined: (bool, bool),
    count: Option<(SharedString, SharedString)>,
    plain_count: bool,
    icon_only: bool,
    tooltip: Option<SharedString>,
    disabled: bool,
}

/// A toggle inside a row.
fn joined_toggle(
    spec: ToggleSpec,
    extras: Extras,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let ToggleSpec {
        testid,
        label,
        glyph,
        pressed,
        variant,
        size,
        on_press,
    } = spec;
    let Extras {
        joined,
        count,
        plain_count,
        icon_only,
        tooltip,
        disabled,
    } = extras;
    // A toggle without a glyph would draw empty.
    let icon_only = icon_only && glyph.is_some();
    let focus = focus_for(&testid, window, cx);
    let extent = size.extent();
    let name = match &count {
        Some((_, count)) => SharedString::from(format!("{label} {count}")),
        None => label.clone(),
    };
    let el = pressable(testid.clone(), &focus, disabled, on_press)
        .aria_label(name.clone())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(lengths::S_2))
        .h(px(extent))
        .min_w(px(extent))
        .px(px(lengths::S_4))
        // Only the outline variant has a border, as the web's: a clear one would still take room.
        .when(variant == ToggleVariant::Outline, |el| {
            el.border_1().border_color(colours::BORDER.hsla())
        })
        .map(|el| match variant {
            // A toggle in a line of text takes no fill: the chosen one is underlined.
            ToggleVariant::Text => {
                let ink = if pressed {
                    colours::FG
                } else {
                    colours::FG_SUBTLE
                };
                let face = Face::new(FaceKind::Control)
                    .hover(None)
                    .hover_ink(colours::FG.hsla())
                    .disabled(disabled);
                el.text_color(ink.hsla()).face(face).when(pressed, |el| {
                    el.underline()
                        .text_decoration_color(colours::SELECT_EDGE.hsla())
                })
            }
            ToggleVariant::Default | ToggleVariant::Outline => {
                segment(el, FaceKind::Control, pressed, disabled, colours::FG_MUTED)
            }
        })
        .role(Role::Button)
        .when_some(tooltip, |el, line| {
            el.delayed_tooltip(tooltip_of(tooltip_card(line)))
        })
        .when(variant == ToggleVariant::Text, |el| {
            el.h_auto()
                .min_w_0()
                .px_0()
                .border_0()
                .text_scale(TextSize::Sm)
                .regular()
        })
        // An outline group shares one edge per pair and rounds only its ends.
        .when(joined.0, |el| el.rounded_l_none().border_l_0())
        .when(joined.1, |el| el.rounded_r_none())
        .when_some(glyph, |el, glyph| el.child(icon(glyph).size(lengths::T_LG)))
        .map(|el| {
            if icon_only {
                el.child(sr_only(label.clone()))
            } else {
                el.child(text(label.clone()))
            }
        })
        .when_some(count, |el, (testid, count)| {
            if plain_count {
                let line = div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(count));
                return el.child(mark(testid, line));
            }
            el.child(
                badge(testid)
                    .variant(BadgeVariant::Count)
                    .attr("slot", "badge")
                    .label(count),
            )
        });
    mark(testid, el)
        .variant(match variant {
            ToggleVariant::Default => "default",
            ToggleVariant::Outline => "outline",
            ToggleVariant::Text => "text",
        })
        .data("size", size.name())
        .flag("pressed", pressed)
        .focus(&focus)
        .widget(Widget {
            disabled,
            role: Some(Role::Button),
            label: Some(name),
            checked: Some(if pressed {
                Toggled::True
            } else {
                Toggled::False
            }),
            ..Widget::default()
        })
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
    disabled: Vec<SharedString>,
    item_prefix: Option<SharedString>,
    counts: Vec<Option<SharedString>>,
    count_testid: SharedString,
    plain_counts: bool,
    icon_only: bool,
    tooltips: Vec<SharedString>,
}

/// A switch between two views drawn as icon toggles. `icons` pair with `items`, `second` presses
/// the second one, and `on_change` runs with the same flag for the press. A press on the chosen one
/// keeps it and does not run `on_change`.
pub fn icon_switch(
    testid: impl Into<SharedString>,
    mut items: Vec<ToggleItem>,
    icons: [&'static str; 2],
    second: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> ToggleGroup {
    for (item, icon) in items.iter_mut().zip(icons) {
        item.icon = Some(icon.into());
    }
    let selected = items.get(usize::from(second)).map(|i| i.value.clone());
    let other = items.get(1).map(|i| i.value.clone());
    let pick = move |value: SharedString, window: &mut Window, cx: &mut App| {
        on_change(Some(&value) == other.as_ref(), window, cx);
    };
    single_pick(testid, items, selected.unwrap_or_default(), pick)
        .icon_only()
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::Kira)
}

/// A toggle row where one value stays picked: `pick` runs with the pressed value. A press on the
/// chosen one keeps it and does not run `pick`.
pub fn single_pick(
    testid: impl Into<SharedString>,
    items: Vec<ToggleItem>,
    selected: impl Into<SharedString>,
    pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
) -> ToggleGroup {
    toggle_group(testid, items, vec![selected.into()]).on_change(move |values, window, cx| {
        if let Some(value) = values.into_iter().next() {
            pick(value, window, cx);
        }
    })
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
        disabled: Vec::new(),
        item_prefix: None,
        counts: Vec::new(),
        count_testid: SharedString::default(),
        plain_counts: false,
        icon_only: false,
        tooltips: Vec::new(),
    }
}

impl ToggleGroup {
    /// A count chip after each label, in item order, marked `testid`.
    #[must_use]
    pub fn counts(
        mut self,
        testid: impl Into<SharedString>,
        counts: Vec<Option<SharedString>>,
    ) -> Self {
        self.count_testid = testid.into();
        self.counts = counts;
        self
    }

    /// Counts as muted text, without the chip.
    #[must_use]
    pub fn plain_counts(mut self) -> Self {
        self.plain_counts = true;
        self
    }

    /// Draws each item's codicon alone; the label stays its name.
    #[must_use]
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// A hover line per item, in item order.
    #[must_use]
    pub fn tooltips(mut self, tooltips: Vec<SharedString>) -> Self {
        self.tooltips = tooltips;
        self
    }

    /// Names the items `<prefix>-<value>`, not `<testid>-<value>`.
    #[must_use]
    pub fn item_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.item_prefix = Some(prefix.into());
        self
    }

    /// Disabled values: dimmed, and no press reaches them.
    #[must_use]
    pub fn disabled_values(mut self, values: impl IntoIterator<Item = SharedString>) -> Self {
        self.disabled = values.into_iter().collect();
        self
    }

    /// No press changes the selection; the items keep their look.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        if read_only {
            self.on_change = None;
        }
        self
    }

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
        let (counts, count_testid) = (self.counts, self.count_testid);
        let tooltips = self.tooltips;
        let prefix = self.item_prefix.unwrap_or_else(|| self.testid.clone());
        let outline = self.variant == ToggleVariant::Outline;
        // The web wraps a tooltipped item alone, so it keeps its own border and both rounded ends.
        let joins = outline && tooltips.is_empty() && !self.icon_only;
        let focuses: Vec<FocusHandle> = self
            .items
            .iter()
            .map(|item| focus_for(&format!("{prefix}-{}", item.value).into(), window, cx))
            .collect();
        let buttons: Vec<AnyElement> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let off = self.disabled.contains(&item.value);
                let change = self.on_change.clone().filter(|_| !off);
                let press: Option<Press> = change.map(|change| {
                    let (selected, value, multiple) =
                        (self.selected.clone(), item.value.clone(), self.multiple);
                    Rc::new(move |w: &mut Window, c: &mut App| {
                        change(toggled(&selected, &value, multiple), w, c);
                    }) as Press
                });
                let button = joined_toggle(
                    ToggleSpec {
                        testid: format!("{prefix}-{}", item.value).into(),
                        label: item.label.clone(),
                        glyph: item.icon.clone(),
                        pressed: self.selected.contains(&item.value),
                        variant: self.variant,
                        size: self.size,
                        on_press: press,
                    },
                    Extras {
                        joined: (joins && index > 0, joins && index + 1 < count),
                        count: counts
                            .get(index)
                            .and_then(|count| count.clone())
                            .map(|count| (count_testid.clone(), count)),
                        plain_count: self.plain_counts,
                        icon_only: self.icon_only,
                        // A bare glyph still says what it is to the pointer.
                        tooltip: tooltips
                            .get(index)
                            .cloned()
                            .or_else(|| self.icon_only.then(|| item.label.clone())),
                        disabled: off,
                    },
                    window,
                    cx,
                );
                let cell = div().child(button);
                if off {
                    faded(cell, DISABLED_ALPHA).into_any_element()
                } else {
                    cell.into_any_element()
                }
            })
            .collect();
        // Arrows move the focus between the toggles; only a press changes the selection.
        let row = div()
            .flex()
            .items_center()
            // Outline toggles touch; the others sit apart.
            .when(!outline, |el| el.gap(px(lengths::S_1)))
            .children(buttons)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(at) = focuses.iter().position(|f| f.is_focused(window)) else {
                    return;
                };
                let next = match event.keystroke.key.as_str() {
                    "down" | "right" => (at + 1) % count,
                    "up" | "left" => (at + count - 1) % count,
                    _ => return,
                };
                cx.stop_propagation();
                focuses[next].focus(window, cx);
            });
        mark(self.testid, row).flag("multiple", self.multiple)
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
            let fill = tint(colours::FG, 0.1);
            let entry = chip(Some(fill), colours::FG.hsla(), Some(colours::BORDER.hsla()))
                .gap(px(lengths::S_2))
                .px(px(lengths::S_3))
                .font_family(crate::controls::DATA_FONT)
                .text_scale(TextSize::Sm)
                .child(
                    mark(
                        "tags-input-item-text",
                        div().py(px(lengths::S_1)).child(selectable(
                            SharedString::from(format!("{}-text-{index}", self.testid)),
                            tag.clone(),
                        )),
                    )
                    .data("slot", "tags-input-item-text"),
                )
                // A bare glyph: a button box would set the chip's height, and the margins give
                // back the room of its clear border.
                .child(
                    div().mx(-px(HAIRLINE)).child(
                        crate::controls::action_button(format!("{}-remove-{index}", self.testid))
                            .variant(crate::controls::ButtonVariant::Toolbar)
                            .size(crate::controls::ButtonSize::Inline)
                            .icon("close")
                            .icon_size(f32::from(IconSize::Xs.px()))
                            .name(self.remove_label.clone())
                            .disabled(self.disabled)
                            .when_some(remove, |button, remove| {
                                button.on_press(move |w, c| remove(index, w, c))
                            }),
                    ),
                );
            mark("tags-input-item", entry)
        });
        let el = frame(if self.invalid {
            colours::ERROR.hsla()
        } else {
            colours::BORDER.hsla()
        })
        .flex_wrap()
        .gap(px(lengths::S_2))
        .min_h(px(lengths::CONTROL_H_LG))
        .px(px(lengths::S_3))
        .py(px(lengths::S_1))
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

/// A row of an open list, marked so a spec can click it by value or label.
fn select_row(value: &SharedString, label: &SharedString) -> impl IntoElement {
    mark("select-row", div().child(text(label.clone())))
        .data("value", value.clone())
        .data("label", label.clone())
}

/// One choice of a select; its trigger and rows draw marked text so a spec can read them.
#[derive(Clone)]
pub struct Choice(pub SharedString);

impl gpui_component::searchable_list::SearchableListItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.0.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(text(self.0.clone()).into_any_element())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        select_row(&self.0, &self.0)
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }
}

/// A choice whose value is not its label, and which may be refused.
#[derive(Clone)]
pub struct Pick {
    pub value: SharedString,
    pub label: SharedString,
    pub disabled: bool,
}

impl gpui_component::searchable_list::SearchableListItem for Pick {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(text(self.label.clone()).into_any_element())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        select_row(&self.value, &self.label)
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }

    fn disabled(&self) -> bool {
        self.disabled
    }
}

/// What a closed select states for specs: its option names and, for one built over
/// `SelectGroup`s, the group labels.
#[derive(Clone, Copy, Default)]
pub struct Listed<'a> {
    pub options: &'a [SharedString],
    pub groups: &'a [SharedString],
    /// The picked values and refusals, for a select built over [`Pick`]s.
    pub picks: &'a [Pick],
    pub picked: Option<usize>,
    /// Test ids of options, by row; a row without one is `{testid}-option-{row}`.
    pub testids: &'a [SharedString],
}

impl<'a, T: AsRef<[SharedString]> + ?Sized> From<&'a T> for Listed<'a> {
    fn from(options: &'a T) -> Self {
        Self {
            options: options.as_ref(),
            ..Self::default()
        }
    }
}

/// [`form_select`] over [`Pick`]s at the app's own size, naming the picked row.
pub fn pick_select(
    testid: impl Into<SharedString>,
    state: &Entity<SelectState<Vec<Pick>>>,
    label: impl Into<SharedString>,
    picks: &[Pick],
    cx: &App,
) -> FormSelect {
    let listed = Listed {
        picks,
        picked: state.read(cx).selected_index(cx).map(|at| at.row),
        ..Listed::default()
    };
    form_select(testid, state, label, SelectSize::Kira, false, false, listed)
}

/// The element [`form_select`] builds.
#[derive(IntoElement)]
pub struct FormSelect {
    body: AnyElement,
    fit: Option<Fit>,
    /// The words of the picked row, to size the box by.
    shown: Option<SharedString>,
    hug: bool,
}

impl FormSelect {
    fit_method!();

    /// As wide as the words it shows, as the web's trigger is.
    #[must_use]
    pub fn hug(mut self) -> Self {
        self.hug = true;
        self
    }
}

impl RenderOnce for FormSelect {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Some(shown) = self.shown.filter(|_| self.hug) else {
            return fitted(self.fit, self.body);
        };
        // Never seen: its line gives the column the picked row's width, chrome included.
        let sizer = column(Space::S0)
            .h_0()
            .overflow_hidden()
            .invisible()
            .text_scale(TextSize::Md)
            .pl(px(lengths::S_3 + lengths::S_1))
            .pr(px(lengths::S_6) + IconSize::Md.px())
            .child(div().whitespace_nowrap().child(shown));
        let hugged = column(Space::S0).flex_none().child(self.body).child(sizer);
        fitted(self.fit, hugged.into_any_element())
    }
}

/// A select that opens a list of choices. gpui-component draws the list and keys; the box here
/// carries the token border, height and invalid state.
pub fn form_select<'a, D>(
    testid: impl Into<SharedString>,
    state: &Entity<SelectState<D>>,
    label: impl Into<SharedString>,
    size: SelectSize,
    invalid: bool,
    disabled: bool,
    listed: impl Into<Listed<'a>>,
) -> FormSelect
where
    D: gpui_component::searchable_list::SearchableListDelegate + 'static,
    <D::Item as gpui_component::searchable_list::SearchableListItem>::Value: PartialEq + Clone,
{
    let testid = testid.into();
    let label = label.into();
    let listed = listed.into();
    let height = match size {
        SelectSize::Kira => lengths::CONTROL_H,
        SelectSize::KiraLg => lengths::CONTROL_H_LG,
    };
    // The default chevron is larger than the web's picker icon.
    let select = framed(Select::new(state), TextSize::Md)
        .icon(IconName::ChevronDown)
        .pl_0()
        .pr(px(lengths::S_1))
        // The select's own wrapper is as tall as its content, so a percent height sits on top.
        .h(px(height - HAIRLINE - HAIRLINE))
        .appearance(false)
        .accessibility_label(label.clone())
        .disabled(disabled);
    let el = frame(if invalid {
        colours::ERROR.hsla()
    } else {
        colours::BORDER.hsla()
    })
    .px(px(lengths::S_3))
    .bg(colours::BG_INPUT.hsla())
    .text_scale(TextSize::Md)
    .when(size == SelectSize::Kira, |el| el.control_height())
    .when(size == SelectSize::KiraLg, |el| el.control_height_lg())
    .child(select)
    // A closed web `<select>` has its options in the tree; a spec reads them the same way.
    .when(crate::mark::RECORDING, |el| {
        let names = listed.options.iter().map(|name| (name, None, false));
        let picks = listed
            .picks
            .iter()
            .map(|p| (&p.label, Some(p.value.clone()), p.disabled));
        el.children(
            names
                .chain(picks)
                .enumerate()
                .map(|(at, (name, value, off))| {
                    let id = listed.testids.get(at).filter(|id| !id.is_empty());
                    mark(
                        id.map_or_else(
                            || SharedString::from(format!("{testid}-option-{at}")),
                            Clone::clone,
                        ),
                        // Read by specs, never drawn: over the trigger it doubled the value.
                        unpainted(div().absolute().child(text(name.clone()))),
                    )
                    .widget(Widget {
                        role: Some(Role::ListBoxOption),
                        label: Some(name.clone()),
                        value,
                        disabled: off,
                        ..Widget::default()
                    })
                }),
        )
        .children(listed.groups.iter().enumerate().map(|(at, name)| {
            mark(format!("{testid}-group-{at}"), div().absolute()).role(Role::Group, name.clone())
        }))
    });
    let el = if disabled {
        faded(el, DISABLED_ALPHA).into_any_element()
    } else {
        el.into_any_element()
    };
    let marked = mark(testid, el).flag("invalid", invalid).widget(Widget {
        disabled,
        role: Some(Role::ComboBox),
        label: Some(label),
        value: listed
            .picked
            .and_then(|at| listed.picks.get(at))
            .map(|p| p.value.clone()),
        ..Widget::default()
    });
    let shown = listed
        .picked
        .and_then(|at| listed.picks.get(at))
        .map(|pick| pick.label.clone());
    FormSelect {
        body: marked.into_any_element(),
        fit: None,
        shown,
        hug: false,
    }
}
