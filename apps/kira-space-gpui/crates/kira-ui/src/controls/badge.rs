//! Badges and the chips built on them: value, branch, path and colour-band chips.
//!
//! gpui-component's `Badge` is a count or dot overlay on another element and `Tag` has no token
//! tints, so the inline pill of the web's `Badge` is drawn here.

use crate::overlay::DelayedTooltip as _;
use crate::scale::IconSize;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};

use super::press::{Face, FaceKind, Press, focus_for};
use super::quiet::clipped_tip;
use super::tone::{DATA_FONT, TINT, Tone, tint};
use crate::{
    icon::icon,
    layout::row,
    mark::{Widget, mark, text},
    overlay::{tooltip_card, tooltip_of},
    scale::{Radius, Space},
    style::{KiraStyle as _, TextSize, Truncate},
    tokens::{Colour, colours, lengths},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BadgeVariant {
    #[default]
    Default,
    /// No fill or text colour of its own: the caller's colour wins.
    Chip,
    Ok,
    Warn,
    Error,
    Info,
    Count,
}

/// The pill of a status tone; a muted one is the plain pill.
impl From<Tone> for BadgeVariant {
    fn from(tone: Tone) -> Self {
        match tone {
            Tone::Ok | Tone::StateOn => Self::Ok,
            Tone::Warn => Self::Warn,
            Tone::Error => Self::Error,
            Tone::Info => Self::Info,
            Tone::Muted => Self::Default,
        }
    }
}

impl BadgeVariant {
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Chip => "chip",
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Info => "info",
            Self::Count => "count",
        }
    }

    /// The fill and text colour, for a pill that lays itself out.
    #[must_use]
    pub fn colours(self) -> (Option<Hsla>, Hsla) {
        let toned = |c: Colour| (Some(tint(c, TINT)), c.hsla());
        match self {
            Self::Default => (Some(colours::BG_INPUT.hsla()), colours::FG_MUTED.hsla()),
            Self::Chip => (None, colours::FG.hsla()),
            Self::Ok => toned(colours::OK),
            Self::Warn => toned(colours::WARN),
            Self::Error => toned(colours::ERROR),
            Self::Info => toned(colours::INFO),
            Self::Count => (Some(colours::BG_INPUT.hsla()), colours::FG.hsla()),
        }
    }
}

/// A hairline pill that takes its line's height and text size. `badge` fixes both; the caller pads
/// and fills this one.
pub fn chip(fill: Option<Hsla>, ink: Hsla, edge: Option<Hsla>) -> Div {
    row(Space::S1)
        .round(Radius::Sm)
        .border_1()
        .border_color(edge.unwrap_or_else(gpui::transparent_black))
        .when_some(fill, |el, fill| el.bg(fill))
        .text_color(ink)
}

#[derive(IntoElement)]
pub struct Badge {
    testid: SharedString,
    variant: BadgeVariant,
    icon: Option<SharedString>,
    data: bool,
    attrs: Vec<(&'static str, SharedString)>,
    fill: Option<Hsla>,
    truncate: bool,
    wrap: bool,
    large: bool,
    icon_size: Option<IconSize>,
    weight: Option<FontWeight>,
    ink: Option<Hsla>,
    edge: Option<Hsla>,
    tip: Option<SharedString>,
    remove: Option<(SharedString, Press)>,
    press: Option<Press>,
    key: Option<SharedString>,
    /// The words of `label`, and how many children come before them.
    words: Option<(usize, SharedString)>,
    children: Vec<AnyElement>,
}

/// A pill of the height of a control's inline row.
pub fn badge(testid: impl Into<SharedString>) -> Badge {
    Badge {
        testid: testid.into(),
        variant: BadgeVariant::Default,
        icon: None,
        data: false,
        attrs: Vec::new(),
        fill: None,
        truncate: false,
        wrap: false,
        large: false,
        icon_size: None,
        weight: None,
        ink: None,
        edge: None,
        tip: None,
        remove: None,
        press: None,
        key: None,
        words: None,
        children: Vec::new(),
    }
}

impl Badge {
    #[must_use]
    pub fn variant(mut self, variant: BadgeVariant) -> Self {
        self.variant = variant;
        self
    }

    /// A codicon name drawn first, 12 px.
    #[must_use]
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// The content came from data: it draws in the data font.
    #[must_use]
    pub fn data_font(mut self, data: bool) -> Self {
        self.data = data;
        self
    }

    /// A `data-<name>` value on the badge's mark.
    #[must_use]
    pub fn attr(mut self, name: &'static str, value: impl Into<SharedString>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }

    /// The fill of a `Chip` badge.
    #[must_use]
    pub fn fill(mut self, fill: Hsla) -> Self {
        self.fill = Some(fill);
        self
    }

    /// A verdict pill: a dialog control's height, 12 px text.
    #[must_use]
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// The icon at a step other than the badge height's own.
    #[must_use]
    pub fn icon_size(mut self, size: IconSize) -> Self {
        self.icon_size = Some(size);
        self
    }

    #[must_use]
    pub fn medium(mut self) -> Self {
        self.weight = Some(FontWeight::MEDIUM);
        self
    }

    /// The normal weight, for a pill inside a control that sets a heavier one.
    #[must_use]
    pub fn normal(mut self) -> Self {
        self.weight = Some(FontWeight::NORMAL);
        self
    }

    /// The text colour of a `Chip` badge.
    #[must_use]
    pub fn ink(mut self, ink: Hsla) -> Self {
        self.ink = Some(ink);
        self
    }

    /// The owner band of `hue` and the ink that reads on it: `None` is no colour, grey sits on the
    /// field ground.
    #[must_use]
    pub fn hue(mut self, hue: Option<Hue>) -> Self {
        let (fill, ink) = match hue {
            None => (colours::BG_INPUT.hsla(), colours::FG_MUTED.hsla()),
            Some(Hue::Grey) => (colours::BG_INPUT.hsla(), colours::FG.hsla()),
            Some(hue) => (hue.band().hsla(), colours::FG.hsla()),
        };
        self.fill = Some(fill);
        self.ink = Some(ink);
        self.attr("hue", hue.map_or("", Hue::name))
    }

    /// The pill is a button: it takes the focus and presses.
    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.press = Some(std::rc::Rc::new(press));
        self
    }

    /// A one-pixel border.
    #[must_use]
    pub fn edge(mut self, edge: Hsla) -> Self {
        self.edge = Some(edge);
        self
    }

    /// The pill's tooltip, as a status or method chip says what it means.
    #[must_use]
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// An "x" after the content that drops the value; `label` names it.
    #[must_use]
    pub fn removable(
        mut self,
        label: impl Into<SharedString>,
        remove: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.remove = Some((label.into(), std::rc::Rc::new(remove)));
        self
    }

    /// Keys the tooltip and the "x" by `key` instead of the test id, for pills that repeat one.
    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// The pill shrinks below its content, which then ends with an ellipsis. A cut `label` shows
    /// whole on hover, unless the pill has a [`Badge::tip`] of its own.
    #[must_use]
    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }

    /// The pill takes as many lines as its words need when the row has no room for them.
    #[must_use]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        if self.words.is_some() {
            return self.child(text(label));
        }
        self.words = Some((self.children.len(), label));
        self
    }
}

impl gpui::ParentElement for Badge {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The "x" of a removable pill: as tall as the pill, so it needs no button box.
fn remove_control(
    owner: &SharedString,
    key: &SharedString,
    label: SharedString,
    press: Press,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let testid = SharedString::from(format!("{owner}-remove"));
    let id = SharedString::from(format!("{key}-remove"));
    let focus = focus_for(&id, window, cx);
    let control = super::press(id, &focus, Face::new(FaceKind::Control), Some(press))
        .aria_label(label.clone())
        .flex_none()
        .child(icon("close").size(lengths::T_MD))
        .delayed_tooltip(tooltip_of(tooltip_card(label.clone())));
    mark(testid, control).focus(&focus).widget(Widget {
        role: Some(Role::Button),
        label: Some(label),
        ..Widget::default()
    })
}

impl RenderOnce for Badge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (fill, colour) = self.variant.colours();
        let count = self.variant == BadgeVariant::Count;
        let mut el = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(if self.large {
                lengths::CONTROL_H_LG
            } else {
                lengths::CONTROL_H_SM
            }))
            .gap(px(if self.large {
                lengths::S_3
            } else {
                lengths::S_2
            }))
            .px(px(if self.large {
                lengths::S_4
            } else {
                lengths::S_2
            }))
            .whitespace_nowrap()
            .text_scale(if self.large {
                TextSize::Md
            } else {
                TextSize::Sm
            })
            .text_color(self.ink.unwrap_or(colour))
            .when_some(self.edge, |el, edge| el.border_1().border_color(edge))
            .when_some(self.weight, |el, weight| el.font_weight(weight))
            .when_some(self.fill.or(fill), |el, fill| el.bg(fill))
            .when(count, |el| {
                el.min_w(px(lengths::CONTROL_H_SM))
                    .justify_center()
                    .rounded_full()
            })
            .when(!count, |el| el.radius_sm());
        if self.data {
            el = el.font_family(DATA_FONT);
        }
        // Words that carry their own cut-text card cut themselves: an ellipsis inherited from the
        // pill would also cut the copy they are measured against.
        let own_cut = self.tip.is_none() && self.words.is_some();
        if self.truncate {
            el = if own_cut {
                el.min_w_0().overflow_hidden()
            } else {
                el.truncated(Truncate::End)
            }
            .flex_shrink(1.0);
        }
        if self.wrap {
            let height = if self.large {
                lengths::CONTROL_H_LG
            } else {
                lengths::CONTROL_H_SM
            };
            el = el
                .h_auto()
                .min_h(px(height))
                .min_w_0()
                .flex_shrink(1.0)
                .whitespace_normal();
        }
        if let Some(name) = self.icon {
            let size = if self.large {
                14.0
            } else {
                lengths::T_XS + 2.0
            };
            let size = self.icon_size.map_or(size, |step| f32::from(step.px()));
            el = el.child(icon(name).size(size));
        }
        let key = self.key.unwrap_or_else(|| self.testid.clone());
        let remove = self
            .remove
            .map(|(label, press)| remove_control(&self.testid, &key, label, press, window, cx));
        let mut children = self.children;
        if let Some((at, words)) = self.words {
            let shown = if self.truncate && self.tip.is_none() {
                clipped_tip(format!("{key}-words:{words}"), words).into_any_element()
            } else if self.wrap {
                div().min_w_0().child(text(words)).into_any_element()
            } else {
                text(words).into_any_element()
            };
            children.insert(at, shown);
        }
        let el = el.children(children).children(remove);
        // A press or a tooltip needs an id; a plain pill stays a plain box.
        let mut focus = None;
        let el = match (self.press, self.tip) {
            (Some(press), tip) => {
                let held = focus_for(&key, window, cx);
                // Filled: no hover.
                let face = Face::new(FaceKind::Control).hover(None);
                let el = super::press(key, &held, face, Some(press)).child(el);
                focus = Some(held);
                match tip {
                    Some(tip) => el
                        .delayed_tooltip(tooltip_of(tooltip_card(tip)))
                        .into_any_element(),
                    None => el.into_any_element(),
                }
            }
            (None, Some(tip)) => el
                .id(key)
                .delayed_tooltip(tooltip_of(tooltip_card(tip)))
                .into_any_element(),
            (None, None) => el.into_any_element(),
        };
        let mut marked = mark(self.testid, el)
            .variant(self.variant.name())
            .flag("data", self.data);
        if let Some(focus) = &focus {
            marked = marked.focus(focus);
        }
        if self.data {
            marked = marked.font_data();
        }
        for (name, value) in self.attrs {
            marked = marked.data(name, value);
        }
        marked
    }
}

/// An icon, then a value that truncates, in a data-font badge: `chip` names the kind.
pub fn value_chip(
    kind: &'static str,
    icon_name: &'static str,
    value: impl Into<SharedString>,
    variant: ChipVariant,
) -> Badge {
    named_value_chip(
        format!("{kind}-chip"),
        kind,
        icon_name,
        value,
        variant.badge(),
    )
}

/// [`value_chip`] under a test id and badge variant of the caller's.
pub fn named_value_chip(
    testid: impl Into<SharedString>,
    kind: &'static str,
    icon_name: &'static str,
    value: impl Into<SharedString>,
    variant: BadgeVariant,
) -> Badge {
    let value: SharedString = value.into();
    let mut chip = badge(testid)
        .variant(variant)
        .icon(icon_name)
        .attr("chip", kind)
        .data_font(true)
        .truncate(true);
    if !value.is_empty() {
        chip = chip.label(value);
    }
    chip
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChipVariant {
    #[default]
    Default,
    Info,
    Warn,
}

impl ChipVariant {
    fn badge(self) -> BadgeVariant {
        match self {
            Self::Default => BadgeVariant::Default,
            Self::Info => BadgeVariant::Info,
            Self::Warn => BadgeVariant::Warn,
        }
    }
}

pub fn branch_chip(name: impl Into<SharedString>, variant: ChipVariant) -> Badge {
    value_chip("branch", "git-branch", name, variant)
}

pub fn path_chip(path: impl Into<SharedString>, variant: ChipVariant) -> Badge {
    value_chip("path", "folder", path, variant)
}

/// The owner hues of the theme, each with a band fill.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hue {
    Red,
    Teal,
    Amber,
    Violet,
    Blue,
    Orange,
    Magenta,
    Green,
    Lime,
    Sky,
    Grey,
}

impl Hue {
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Teal => "teal",
            Self::Amber => "amber",
            Self::Violet => "violet",
            Self::Blue => "blue",
            Self::Orange => "orange",
            Self::Magenta => "magenta",
            Self::Green => "green",
            Self::Lime => "lime",
            Self::Sky => "sky",
            Self::Grey => "grey",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "red" => Self::Red,
            "teal" => Self::Teal,
            "amber" => Self::Amber,
            "violet" => Self::Violet,
            "blue" => Self::Blue,
            "orange" => Self::Orange,
            "magenta" => Self::Magenta,
            "green" => Self::Green,
            "lime" => Self::Lime,
            "sky" => Self::Sky,
            "grey" => Self::Grey,
            _ => return None,
        })
    }

    /// The band fill at rest and under the pointer.
    pub fn bands(self) -> (Colour, Colour) {
        let hover = match self {
            Self::Red => colours::HUE_RED_BAND_HOVER,
            Self::Teal => colours::HUE_TEAL_BAND_HOVER,
            Self::Amber => colours::HUE_AMBER_BAND_HOVER,
            Self::Violet => colours::HUE_VIOLET_BAND_HOVER,
            Self::Blue => colours::HUE_BLUE_BAND_HOVER,
            Self::Orange => colours::HUE_ORANGE_BAND_HOVER,
            Self::Magenta => colours::HUE_MAGENTA_BAND_HOVER,
            Self::Green => colours::HUE_GREEN_BAND_HOVER,
            Self::Lime => colours::HUE_LIME_BAND_HOVER,
            Self::Sky => colours::HUE_SKY_BAND_HOVER,
            Self::Grey => colours::HUE_GREY_BAND_HOVER,
        };
        (self.band(), hover)
    }

    fn band(self) -> Colour {
        match self {
            Self::Red => colours::HUE_RED_BAND,
            Self::Teal => colours::HUE_TEAL_BAND,
            Self::Amber => colours::HUE_AMBER_BAND,
            Self::Violet => colours::HUE_VIOLET_BAND,
            Self::Blue => colours::HUE_BLUE_BAND,
            Self::Orange => colours::HUE_ORANGE_BAND,
            Self::Magenta => colours::HUE_MAGENTA_BAND,
            Self::Green => colours::HUE_GREEN_BAND,
            Self::Lime => colours::HUE_LIME_BAND,
            Self::Sky => colours::HUE_SKY_BAND,
            Self::Grey => colours::HUE_GREY_BAND,
        }
    }
}

/// An owner reference on the owner's band; `None` is no colour, grey sits on the field ground.
pub fn colour_chip(hue: Option<Hue>, label: impl Into<SharedString>) -> Badge {
    named_colour_chip("colour-chip", hue, label)
}

/// [`colour_chip`] under the test id its owner's specs read.
pub fn named_colour_chip(
    testid: impl Into<SharedString>,
    hue: Option<Hue>,
    label: impl Into<SharedString>,
) -> Badge {
    badge(testid)
        .variant(BadgeVariant::Chip)
        .data_font(true)
        .hue(hue)
        .child(text(label))
}
