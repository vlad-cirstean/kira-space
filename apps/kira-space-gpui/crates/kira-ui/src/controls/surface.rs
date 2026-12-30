//! Cards, alerts, empty and inline states, disclosures and key-value lists.
//!
//! gpui-component's `Alert`, `Empty`, `Collapsible` and `DescriptionList` draw from the theme's
//! palette and own spacing and carry no variant or state values; these draw the web's recipes from
//! tokens and keep the mark values a spec reads.

use crate::ScrollThumbs as _;
use crate::scale::{CARD_PAD_X, START_MEDIA_H};
use std::ops::Range;
use std::panic::Location;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, ElementId, FocusHandle, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, Toggled, Window, div, px,
};

use super::press::{Face, FaceKind, Press, focus_for, press, radio_press};
use super::spinner::{SpinnerIcon, delayed, spinner_unmarked};
use super::tone::{TINT, Tone, tint};
use crate::icon::icon;
use crate::mark::{Widget, caps, mark, text};
use crate::scale::Width;
use crate::setters::{Fit, fit_method, fitted, setters};
use crate::style::{KiraStyle as _, TextSize, Truncate, faded};
use crate::tokens::{Colour, colours, lengths};

macro_rules! parent {
    ($ty:ty) => {
        impl gpui::ParentElement for $ty {
            fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
                self.children.extend(elements);
            }
        }
    };
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CardVariant {
    /// A box inside a form or pane, text only.
    #[default]
    Inset,
    /// A titled block in a detail pane.
    Section,
    /// A box of rows on the elevated fill.
    List,
    /// A bordered section with no fill, the web's `ApprovalBox`.
    Plain,
    /// One choice of a radio set, the web's `RadioGroupCard`: a row, checked by `selected`, named
    /// by `label`.
    Radio,
}

impl CardVariant {
    pub fn name(self) -> &'static str {
        match self {
            Self::Inset => "inset",
            Self::Section => "section",
            Self::List => "list",
            Self::Plain => "plain",
            Self::Radio => "radio",
        }
    }
}

#[derive(IntoElement)]
pub struct Card {
    variant: CardVariant,
    testid: Option<SharedString>,
    data: Vec<(&'static str, SharedString)>,
    selected: Option<bool>,
    tone: Option<Tone>,
    on_press: Option<Press>,
    key: Option<SharedString>,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
}

pub fn card(variant: CardVariant) -> Card {
    Card {
        variant,
        testid: None,
        data: Vec::new(),
        selected: None,
        tone: None,
        on_press: None,
        key: None,
        label: None,
        children: Vec::new(),
    }
}

impl Card {
    /// The card's test id; `card` without one.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    /// A `data-<name>` value on the card's mark.
    #[must_use]
    pub fn data(mut self, name: &'static str, value: impl Into<SharedString>) -> Self {
        self.data.push((name, value.into()));
        self
    }

    /// The picked card of a set: the selection fill and edge. A card told either way keeps the
    /// edge's width, so a pick moves nothing.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// A card that states a status: the tone's edge and tint.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// A card to pick: reached by Tab, pressed by click, Enter or Space.
    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(std::rc::Rc::new(press));
        self
    }

    /// The accessible name of a card to pick.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keys the press by `key` instead of the test id, for cards that repeat one.
    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }
}

parent!(Card);

/// The fill and spacing of [`CardVariant::Inset`], less the radius.
pub(super) fn inset<E: Styled>(el: E) -> E {
    el.gap(px(lengths::S_3))
        .px(px(lengths::S_4))
        .py(px(lengths::S_3))
        .bg(colours::BG_INPUT.hsla())
}

fn edged<E: Styled>(el: E, edge: Hsla) -> E {
    el.border_1().border_color(edge)
}

/// What a card looks like, apart from what presses it.
#[derive(Clone, Copy)]
struct CardLook {
    variant: CardVariant,
    tone: Option<Tone>,
    selected: Option<bool>,
}

impl CardLook {
    fn radio<E: Styled + FluentBuilder>(self, el: E) -> E {
        let checked = self.selected == Some(true);
        let edge = if checked {
            colours::SELECT_EDGE
        } else {
            colours::BORDER
        };
        let el = el
            .flex()
            .items_center()
            .min_w_0()
            .radius()
            .gap(px(lengths::S_3))
            .px(px(CARD_PAD_X))
            .py(px(lengths::S_4))
            .medium()
            .when(checked, |el| el.bg(colours::SELECT.hsla()));
        edged(el, edge.hsla())
    }

    fn dress<E: Styled + FluentBuilder>(self, el: E) -> E {
        if self.variant == CardVariant::Radio {
            return self.radio(el);
        }
        let el = el.flex().flex_col().min_w_0();
        let el = if self.variant == CardVariant::Plain {
            el.radius_sm()
        } else {
            el.radius()
        };
        let el = match self.variant {
            CardVariant::Inset => inset(el),
            CardVariant::Section => el.bg(colours::BG_ELEVATED.hsla()),
            CardVariant::List => el.p(px(lengths::S_2)).bg(colours::BG_ELEVATED.hsla()),
            CardVariant::Plain => el.gap(px(lengths::S_4)).p(px(lengths::S_5)),
            CardVariant::Radio => el,
        };
        let el = match self.tone {
            Some(tone) => el.bg(tint(tone.colour(), TINT)),
            None => el,
        };
        let picked = self.selected == Some(true);
        let el = el.when(picked, |el| el.bg(colours::SELECT.hsla()));
        let edge = if picked {
            Some(colours::SELECT_EDGE.hsla())
        } else if let Some(tone) = self.tone {
            Some(tone.colour().hsla())
        } else if self.variant == CardVariant::Plain {
            Some(colours::BORDER.hsla())
        } else {
            self.selected.map(|_| gpui::transparent_black())
        };
        el.when_some(edge, edged)
    }
}

fn toggled(selected: Option<bool>) -> Toggled {
    if selected == Some(true) {
        Toggled::True
    } else {
        Toggled::False
    }
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let testid = self.testid.unwrap_or_else(|| "card".into());
        let look = CardLook {
            variant: self.variant,
            tone: self.tone,
            selected: self.selected,
        };
        // The mark reads nothing off the erased element, so a radio card states itself.
        let radio = (self.variant == CardVariant::Radio).then(|| Widget {
            role: Some(Role::RadioButton),
            label: self.label.clone(),
            checked: Some(toggled(self.selected)),
            ..Widget::default()
        });
        let (el, focus) = match self.on_press {
            Some(press) => {
                let key = self.key.unwrap_or_else(|| testid.clone());
                let focus = focus_for(&key, window, cx);
                // A card is filled: only an unchosen radio card answers the pointer.
                let face = Face::new(FaceKind::Control).hover(None);
                let button = if look.variant == CardVariant::Radio {
                    let chosen = look.selected == Some(true);
                    let face = face.hover((!chosen).then(|| colours::BG_INPUT.hsla()));
                    radio_press(key, &focus, chosen, face, Some(press))
                } else {
                    super::press::press(key, &focus, face, Some(press))
                };
                let button = match self.label {
                    Some(label) => button.aria_label(label),
                    None => button,
                };
                let button = look.dress(button).children(self.children);
                (button.into_any_element(), Some(focus))
            }
            None => (
                look.dress(div()).children(self.children).into_any_element(),
                None,
            ),
        };
        let mut marked = mark(testid, el).variant(self.variant.name());
        if let Some(focus) = &focus {
            marked = marked.focus(focus);
        }
        if let Some(widget) = radio {
            marked = marked.widget(widget);
        }
        if self.selected == Some(true) {
            marked = marked.flag("selected", true);
        }
        if let Some(tone) = self.tone {
            marked = marked.data("tone", tone.name());
        }
        for (name, value) in self.data {
            marked = marked.data(name, value);
        }
        marked
    }
}

/// A titled block of a pane, the web's `DetailSection`: a section card with a small-caps head and
/// the actions at its right. `testid` names the card where the web names it.
pub fn detail_section(
    testid: Option<&'static str>,
    title: impl Into<SharedString>,
    actions: Option<AnyElement>,
    body: impl IntoElement,
) -> AnyElement {
    let body = div().gap(px(lengths::S_4)).p(px(lengths::S_5)).child(body);
    section(testid, title.into(), actions, body)
}

/// [`detail_section`] whose body reaches the card's edges, the web's `flush`.
pub fn flush_detail_section(
    testid: Option<&'static str>,
    title: impl Into<SharedString>,
    actions: Option<AnyElement>,
    body: impl IntoElement,
) -> AnyElement {
    section(testid, title.into(), actions, div().child(body))
}

fn section(
    testid: Option<&'static str>,
    title: SharedString,
    actions: Option<AnyElement>,
    body: gpui::Div,
) -> AnyElement {
    let head = div()
        .flex()
        .items_center()
        .gap(px(lengths::S_3))
        .h(px(lengths::CONTROL_H))
        .px(px(lengths::S_5))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .child(caps(title)),
        )
        .when_some(actions, gpui::ParentElement::child);
    let look = CardLook {
        variant: CardVariant::Section,
        tone: None,
        selected: None,
    };
    let card = look.dress(div()).child(head).child(body.flex().flex_col());
    match testid {
        Some(testid) => mark(testid, card)
            .variant(CardVariant::Section.name())
            .into_any_element(),
        None => card.into_any_element(),
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AlertVariant {
    Error,
    Warn,
    #[default]
    Info,
}

impl AlertVariant {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }

    /// Fill tone, text colour and icon colour; the readable text token for warn and info.
    fn colours(self) -> (Colour, Colour, Colour) {
        match self {
            Self::Error => (colours::ERROR, colours::ERROR, colours::ERROR),
            Self::Warn => (colours::WARN, colours::WARN_TEXT, colours::WARN),
            Self::Info => (colours::INFO, colours::NOTE_TEXT, colours::INFO),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warning",
            Self::Info => "info",
        }
    }
}

#[derive(IntoElement)]
pub struct Alert {
    variant: AlertVariant,
    /// `None`: the tone's icon; `Some(None)`: no icon.
    icon: Option<Option<SharedString>>,
    strip: bool,
    action: Option<AnyElement>,
    testid: Option<SharedString>,
    region: Option<SharedString>,
    children: Vec<AnyElement>,
    fit: Option<Fit>,
}

pub fn alert(variant: AlertVariant) -> Alert {
    Alert {
        variant,
        icon: None,
        strip: false,
        action: None,
        testid: None,
        region: None,
        children: Vec::new(),
        fit: None,
    }
}

/// A red alert holding one message, under `testid`; nothing at all without one. Pass it to
/// `children`, which then takes no room for an absent error.
pub fn error_alert(
    testid: impl Into<SharedString>,
    message: Option<impl Into<SharedString>>,
) -> ErrorAlert {
    ErrorAlert(message.map(|message| {
        let message: SharedString = message.into();
        alert(AlertVariant::Error)
            .testid(testid)
            .child(text(message))
    }))
}

/// A red alert around a body that is more than a line of plain text: a button beside the words,
/// or words in another font.
pub fn error_alert_around(testid: impl Into<SharedString>, body: impl IntoElement) -> Alert {
    alert(AlertVariant::Error).testid(testid).child(body)
}

pub struct ErrorAlert(Option<Alert>);

impl ErrorAlert {
    /// Flush across its container, as a band under a toolbar.
    #[must_use]
    pub fn strip(mut self) -> Self {
        self.0 = self.0.map(|alert| alert.strip(true));
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.0 = self.0.map(|alert| alert.action(action));
        self
    }
}

impl IntoIterator for ErrorAlert {
    type Item = Alert;
    type IntoIter = std::option::IntoIter<Alert>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Alert {
    /// A named region in place of an alert, for a box that must not interrupt.
    #[must_use]
    pub fn region(mut self, label: impl Into<SharedString>) -> Self {
        self.region = Some(label.into());
        self
    }

    fit_method!();

    /// The alert's test id; `alert` without one.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    /// A control at the end of the line, the web's `AlertAction`: a strip's Reconnect or Retry.
    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    #[must_use]
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(Some(name.into()));
        self
    }

    #[must_use]
    pub fn no_icon(mut self) -> Self {
        self.icon = Some(None);
        self
    }

    /// A top-of-view banner: no radius.
    #[must_use]
    pub fn strip(mut self, strip: bool) -> Self {
        self.strip = strip;
        self
    }
}

parent!(Alert);

impl RenderOnce for Alert {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (fill, text_colour, icon_colour) = self.variant.colours();
        let glyph = match self.icon {
            None => Some(SharedString::from(self.variant.icon())),
            Some(glyph) => glyph,
        };
        let el = div()
            .flex()
            .items_start()
            .gap(px(lengths::S_4))
            .px(px(10.0))
            .py(px(lengths::S_4))
            .text_scale(TextSize::Md)
            .text_color(text_colour.hsla())
            .bg(tint(fill, TINT))
            .when(!self.strip, |el| el.radius())
            .when_some(glyph, |el, glyph| {
                el.child(
                    div()
                        .mt(px(1.0))
                        .text_color(icon_colour.hsla())
                        .child(icon(glyph).size(lengths::T_LG)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .children(self.children),
            )
            .when_some(self.action, |el, action| {
                el.child(div().flex_none().self_center().child(action))
            });
        let marked = mark(self.testid.unwrap_or_else(|| "alert".into()), el)
            .data("slot", "alert")
            .variant(self.variant.name())
            .flag("strip", self.strip)
            .widget(Widget {
                role: Some(if self.region.is_some() {
                    Role::Region
                } else {
                    Role::Alert
                }),
                label: self.region,
                ..Widget::default()
            });
        fitted(self.fit, marked.into_any_element())
    }
}

/// The web's `w-105`.
const START_W: f32 = 420.0;

/// The one empty or unavailable view. `loading` shows a spinner after the spinner delay and stays
/// invisible before it, so the box does not jump.
#[derive(IntoElement)]
pub struct EmptyState {
    site: &'static Location<'static>,
    icon: Option<SharedString>,
    title: SharedString,
    description: Option<SharedString>,
    strong: Option<Range<usize>>,
    fill: bool,
    loading: bool,
    testid: Option<SharedString>,
    children: Vec<AnyElement>,
    start: bool,
    secondary: Vec<AnyElement>,
    fit: Option<Fit>,
}

#[track_caller]
pub fn empty_state(title: impl Into<SharedString>) -> EmptyState {
    EmptyState {
        site: Location::caller(),
        icon: None,
        title: title.into(),
        description: None,
        strong: None,
        fill: false,
        loading: false,
        testid: None,
        children: Vec::new(),
        start: false,
        secondary: Vec::new(),
        fit: None,
    }
}

/// The front door of a module, the web's `ModuleStart`: a large title at the top, the primary
/// action as a child and the others in `secondary`.
#[track_caller]
pub fn module_start(title: impl Into<SharedString>) -> EmptyState {
    EmptyState {
        start: true,
        ..empty_state(title)
    }
}

impl EmptyState {
    fit_method!();

    #[must_use]
    pub fn secondary(mut self, action: impl IntoElement) -> Self {
        self.secondary.push(action.into_any_element());
        self
    }

    /// Bolds this byte range of the description, as a `<strong>` in the web's does.
    #[must_use]
    pub fn strong(mut self, range: Range<usize>) -> Self {
        self.strong = Some(range);
        self
    }
}

setters!(EmptyState {
    icon: opt_text,
    description: opt_text,
    testid: opt_text,
    fill: val(bool),
    loading: val(bool),
});

parent!(EmptyState);

impl RenderOnce for EmptyState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let site = ElementId::CodeLocation(*self.site);
        let shown = delayed(site, self.loading, window, cx);
        let media = if self.loading {
            Some(spinner_unmarked(24.0, SpinnerIcon::Loading).into_any_element())
        } else {
            self.icon
                .map(|name| icon(name).size(24.0).into_any_element())
        };
        let start = self.start;
        let el = div()
            .flex()
            .flex_col()
            .items_center()
            // A module's front door sits at the top, as the web's does in its block parent.
            .when(!start, |el| el.justify_center())
            .p(px(if start { lengths::S_5 } else { 24.0 }))
            .gap(px(if start { lengths::S_6 } else { lengths::S_4 }))
            .text_center()
            .when(self.fill, |el| el.size_full())
            .when_some(media, |el, media| {
                let media = div().text_color(colours::FG_SUBTLE.hsla()).child(media);
                let media = mark("empty-icon", media).data("slot", "empty-icon");
                el.child(div().when(start, |el| el.h(px(START_MEDIA_H))).child(media))
            })
            .child(
                div()
                    .text_scale(if start { TextSize::Xl } else { TextSize::Md })
                    .text_color(if start {
                        colours::FG.hsla()
                    } else {
                        colours::FG_MUTED.hsla()
                    })
                    .child(text(self.title)),
            )
            .when_some(self.description, |el, description| {
                let bold = HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..HighlightStyle::default()
                };
                let words = text(description).highlights(self.strong.map(|range| (range, bold)));
                // The web's `max-w-sm`.
                let line = div().max_w(Width::W96.px()).child(words);
                el.child(if start {
                    line.max_w(px(START_W))
                        .text_scale(TextSize::Md)
                        .text_color(colours::FG_MUTED.hsla())
                } else {
                    line.text_scale(TextSize::Sm)
                        .text_color(colours::FG_SUBTLE.hsla())
                })
            })
            .when(!self.children.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .when(!start, |el| el.flex_col().gap(px(10.0)))
                        .when(start, |el| {
                            el.flex_wrap().justify_center().gap(px(lengths::S_3))
                        })
                        .items_center()
                        .children(self.children),
                )
            })
            .when(!self.secondary.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .max_w(px(START_W))
                        .gap(px(lengths::S_3))
                        .children(self.secondary),
                )
            });
        // Transparent, not hidden: hidden text is shaped but never painted, which no mark records.
        let el = if self.loading && !shown {
            faded(el, 0.0).into_any_element()
        } else {
            el.into_any_element()
        };
        // One mark, as the web's root. A spinner not yet shown answers to no name of its own.
        let testid = self.testid.filter(|_| !self.loading || shown);
        let marked = mark(testid.unwrap_or_else(|| "empty-state".into()), el)
            .data("slot", "empty-state")
            .flag("loading", self.loading);
        fitted(self.fit, marked.into_any_element())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InlineKind {
    Loading,
    Empty,
    Error,
}

impl InlineKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Empty => "empty",
            Self::Error => "error",
        }
    }
}

/// The loading, empty or error line of a list or popover. A loading line appears after the spinner
/// delay.
#[derive(IntoElement)]
pub struct InlineState {
    site: &'static Location<'static>,
    kind: InlineKind,
    testid: Option<&'static str>,
    flush: bool,
    children: Vec<AnyElement>,
}

#[track_caller]
pub fn inline_state(kind: InlineKind) -> InlineState {
    InlineState {
        site: Location::caller(),
        kind,
        testid: None,
        flush: false,
        children: Vec::new(),
    }
}

parent!(InlineState);

impl InlineState {
    /// A test id that is there only while the line is, unlike a mark around it.
    pub fn marked(mut self, testid: &'static str) -> Self {
        self.testid = Some(testid);
        self
    }

    /// Without its own padding, inside a block that already has one.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl RenderOnce for InlineState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let loading = self.kind == InlineKind::Loading;
        let site = ElementId::CodeLocation(*self.site);
        let shown = delayed(site, loading, window, cx);
        if loading && !shown {
            return div().into_any_element();
        }
        let el = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .when(!self.flush, |el| {
                el.px(px(lengths::S_3)).py(px(lengths::S_2))
            })
            .text_scale(TextSize::Sm)
            .text_color(if self.kind == InlineKind::Error {
                colours::ERROR.hsla()
            } else {
                colours::FG_SUBTLE.hsla()
            })
            .when(loading, |el| {
                el.child(spinner_unmarked(13.0, SpinnerIcon::Loading))
            })
            .children(self.children);
        let line = mark("inline-state", el)
            .data("kind", self.kind.name())
            .widget(Widget {
                role: match self.kind {
                    InlineKind::Error => Some(Role::Alert),
                    InlineKind::Loading => Some(Role::Status),
                    InlineKind::Empty => None,
                },
                ..Widget::default()
            });
        match self.testid {
            Some(testid) => mark(testid, div().child(line)).into_any_element(),
            None => line.into_any_element(),
        }
    }
}

/// A collapsible block with a chevron toggle. The caller owns `open`.
#[derive(IntoElement)]
pub struct Disclosure {
    testid: SharedString,
    label: Option<SharedString>,
    glyph: Option<(SharedString, Hsla)>,
    meta: bool,
    underlined: bool,
    heading: bool,
    section: bool,
    open: bool,
    fill: bool,
    shrink: bool,
    aside: Option<AnyElement>,
    on_toggle: Option<Toggle>,
    children: Vec<AnyElement>,
}

pub fn disclosure(testid: impl Into<SharedString>) -> Disclosure {
    Disclosure {
        testid: testid.into(),
        label: None,
        glyph: None,
        meta: false,
        underlined: false,
        heading: false,
        section: false,
        open: false,
        fill: false,
        shrink: false,
        aside: None,
        on_toggle: None,
        children: Vec::new(),
    }
}

impl Disclosure {
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The head of a list section: padded, small and medium weight, over a body that sets its
    /// own spacing.
    #[must_use]
    pub fn section(mut self) -> Self {
        self.section = true;
        self
    }

    /// A coloured icon between the chevron and the label.
    #[must_use]
    pub fn glyph(mut self, name: impl Into<SharedString>, colour: Hsla) -> Self {
        self.glyph = Some((name.into(), colour));
        self
    }

    /// A secondary disclosure: small muted text.
    #[must_use]
    pub fn meta(mut self, meta: bool) -> Self {
        self.meta = meta;
        self
    }

    /// The web's `link-meta` button as trigger: underlined words in its one-pixel clear border.
    #[must_use]
    pub fn underlined(mut self) -> Self {
        self.underlined = true;
        self
    }

    /// A collapsible section heading: an uppercase subtle label, the aside at the right.
    #[must_use]
    pub fn heading(mut self) -> Self {
        self.heading = true;
        self
    }

    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The body takes the height the parent leaves, for a list that scrolls itself.
    #[must_use]
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// The body keeps its own height and scrolls when the parent caps it.
    #[must_use]
    pub fn shrink(mut self, shrink: bool) -> Self {
        self.shrink = shrink;
        self
    }

    /// Drawn after the label, across the rest of the header.
    #[must_use]
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    /// Runs with the new open state.
    #[must_use]
    pub fn on_toggle(mut self, toggle: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(std::rc::Rc::new(toggle));
        self
    }
}

parent!(Disclosure);

/// The pressed head of something that folds: a [`disclosure`], or a field section's title.
pub(crate) fn fold_head(
    testid: impl Into<SharedString>,
    focus: &FocusHandle,
    open: bool,
    on_press: Option<Press>,
) -> Stateful<Div> {
    let face = Face::new(FaceKind::Control).hover(None);
    press(testid.into(), focus, face, on_press).aria_expanded(open)
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(&self.testid, window, cx);
        let open = self.open;
        let press: Option<Press> = self.on_toggle.map(|toggle| {
            std::rc::Rc::new(move |w: &mut Window, c: &mut App| toggle(!open, w, c)) as Press
        });
        let header = fold_head(self.testid.clone(), &focus, open, press)
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .w_full()
            .min_w_0()
            .cursor_default()
            .text_scale(if self.meta || self.heading {
                TextSize::Sm
            } else {
                TextSize::Md
            })
            .text_color(if self.heading {
                colours::FG_SUBTLE.hsla()
            } else if self.meta {
                colours::FG_MUTED.hsla()
            } else {
                colours::FG.hsla()
            })
            .when(self.heading, |el| {
                el.h(px(lengths::CONTROL_H_SM)).px(px(lengths::S_3))
            })
            .when(self.section, |el| el.section_head().medium())
            .child(
                // The part a spec presses, as the web's collapsible names it.
                mark(
                    "disclosure-trigger",
                    div()
                        .flex()
                        .items_center()
                        .gap(px(if self.section {
                            lengths::S_3
                        } else {
                            lengths::S_2
                        }))
                        .when(self.underlined, |el| {
                            el.underline()
                                .text_decoration_color(colours::BORDER.hsla())
                                .framed()
                        })
                        .child(
                            icon(if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            })
                            .size(12.0),
                        )
                        .when_some(self.glyph, |el, (name, colour)| {
                            el.child(div().text_color(colour).child(icon(name).size(13.0)))
                        })
                        .when_some(self.label, |el, label| {
                            el.child(if self.heading {
                                caps(label).into_any_element()
                            } else {
                                text(label).into_any_element()
                            })
                        }),
                )
                .data("slot", "collapsible-trigger"),
            )
            .when_some(self.aside, |el, aside| {
                el.child(div().flex_1().min_w_0().child(aside))
            });
        let (fill, shrink, section) = (self.fill, self.shrink, self.section);
        let body = SharedString::from(format!("{}-body", self.testid));
        // A header alone takes no body room.
        let has_body = open && !self.children.is_empty();
        div()
            .flex()
            .flex_col()
            .when(fill || shrink, |el| el.min_h_0())
            .when(fill && open, |el| el.flex_1())
            .child(mark(self.testid, header).focus(&focus).flag("open", open))
            .when(has_body, |el| {
                let content = div()
                    .flex()
                    .flex_col()
                    .when(fill || shrink, |el| el.min_h_0())
                    .when(fill, |el| el.flex_1())
                    .when(!section, |el| el.gap(px(lengths::S_4)).pt(px(lengths::S_2)))
                    .children(self.children);
                if shrink {
                    el.child(content.id(body).overflow_y_scroll().thumbs())
                } else {
                    el.child(content)
                }
            })
    }
}

type Toggle = std::rc::Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyValueDensity {
    #[default]
    Default,
    Compact,
    Approval,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyValueColumns {
    /// Keys as wide as the widest.
    #[default]
    Auto,
    /// 72 px keys.
    Fixed,
    /// 96 px keys.
    Approval,
}

impl KeyValueColumns {
    /// The key column's width; `None` sizes it to the widest key.
    pub fn width(self) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::Fixed => Some(72.0),
            Self::Approval => Some(96.0),
        }
    }
}

#[derive(IntoElement)]
pub struct KeyValueRow {
    columns: KeyValueColumns,
    density: KeyValueDensity,
    testid: Option<SharedString>,
    key: SharedString,
    value: AnyElement,
}

/// One key beside its value, for a value that is an element rather than text.
pub fn key_value_row(
    columns: KeyValueColumns,
    key: impl Into<SharedString>,
    value: impl IntoElement,
) -> KeyValueRow {
    KeyValueRow {
        columns,
        density: KeyValueDensity::Approval,
        testid: None,
        key: key.into(),
        value: value.into_any_element(),
    }
}

impl KeyValueRow {
    #[must_use]
    pub fn density(mut self, density: KeyValueDensity) -> Self {
        self.density = density;
        self
    }

    /// Marks the row; unmarked without one.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }
}

impl RenderOnce for KeyValueRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let size = match self.density {
            KeyValueDensity::Compact => TextSize::Sm,
            KeyValueDensity::Default | KeyValueDensity::Approval => TextSize::Md,
        };
        // Approval keys are a step smaller than their values, as the web's.
        let approval = self.density == KeyValueDensity::Approval;
        let row = div()
            .flex()
            .items_baseline()
            .gap(px(lengths::S_5))
            .text_scale(size)
            .child(mark(
                "key-value-term",
                div()
                    .flex_none()
                    .when_some(self.columns.width(), |el, width| el.w(px(width)))
                    .text_color(colours::FG_MUTED.hsla())
                    .when(approval, |el| el.text_scale(TextSize::Sm))
                    .child(text(self.key)),
            ))
            .child(mark(
                "key-value-definition",
                div().min_w_0().flex_1().child(self.value),
            ));
        match self.testid {
            Some(testid) => mark(testid, row).into_any_element(),
            None => row.into_any_element(),
        }
    }
}

/// Key and value rows in two columns.
#[derive(IntoElement)]
pub struct KeyValueList {
    density: KeyValueDensity,
    columns: KeyValueColumns,
    rows: Vec<(SharedString, KeyValue)>,
    data: Vec<bool>,
    data_keys: bool,
    wrap: bool,
    row_marks: Vec<SharedString>,
}

enum KeyValue {
    Text(SharedString),
    Element(AnyElement),
}

pub fn key_value_list<K: Into<SharedString>, V: Into<SharedString>>(
    density: KeyValueDensity,
    columns: KeyValueColumns,
    rows: impl IntoIterator<Item = (K, V)>,
) -> KeyValueList {
    let rows: Vec<(SharedString, KeyValue)> = rows
        .into_iter()
        .map(|(k, v)| (k.into(), KeyValue::Text(v.into())))
        .collect();
    KeyValueList {
        density,
        columns,
        data: vec![false; rows.len()],
        rows,
        data_keys: false,
        wrap: false,
        row_marks: Vec::new(),
    }
}

impl KeyValueList {
    /// Adds a row whose value is an element rather than text.
    #[must_use]
    pub fn element(mut self, key: impl Into<SharedString>, value: impl IntoElement) -> Self {
        self.rows
            .push((key.into(), KeyValue::Element(value.into_any_element())));
        self.data.push(false);
        self
    }

    /// Marks each row by its own name, in row order, instead of the shared one.
    #[must_use]
    pub fn row_marks<M: Into<SharedString>>(mut self, marks: impl IntoIterator<Item = M>) -> Self {
        self.row_marks = marks.into_iter().map(Into::into).collect();
        self
    }

    /// Draws every value in the data font.
    #[must_use]
    pub fn data_values(mut self) -> Self {
        self.data.fill(true);
        self
    }

    /// Draws the keys in the data font too, for names that came from data.
    #[must_use]
    pub fn data_keys(mut self) -> Self {
        self.data_keys = true;
        self
    }

    /// Long values break onto more lines instead of being cut.
    #[must_use]
    pub fn wrap_values(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// Draws the values of these rows in the data font.
    #[must_use]
    pub fn data_rows(mut self, rows: impl IntoIterator<Item = usize>) -> Self {
        for row in rows {
            if let Some(data) = self.data.get_mut(row) {
                *data = true;
            }
        }
        self
    }
}

/// How far a data-font value sits below a UI-font key on one baseline, as the web's grid aligns
/// them; negative where the key is the one that moves. The browser rounds both font metrics.
fn data_baseline_drop(size: TextSize, window: &mut Window) -> f32 {
    let ui = window.text_style().font();
    let mut data = ui.clone();
    data.family = super::tone::DATA_FONT.into();
    let text = window.text_system();
    // Twice the baseline's distance from the middle of its line box.
    let below_middle = |font: &gpui::Font| {
        let id = text.resolve_font(font);
        f32::from(text.ascent(id, size.size())).round()
            - f32::from(text.descent(id, size.size())).abs().round()
    };
    (below_middle(&ui) - below_middle(&data)) / 2.0
}

/// The widest key as the `Auto` column sizes itself.
fn widest_key(
    rows: &[(SharedString, KeyValue)],
    size: TextSize,
    data: bool,
    window: &mut Window,
) -> f32 {
    let mut font = window.text_style().font();
    if data {
        font.family = super::tone::DATA_FONT.into();
    }
    rows.iter()
        .flat_map(|(key, _)| key.split('\n'))
        .map(|key| {
            let key = SharedString::from(key.to_owned());
            let run = gpui::TextRun {
                len: key.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(key, size.size(), &[run], None);
            f32::from(line.width)
        })
        .fold(0.0, f32::max)
}

impl RenderOnce for KeyValueList {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let (gap, size) = match self.density {
            KeyValueDensity::Default => (lengths::S_2, TextSize::Md),
            KeyValueDensity::Compact => (lengths::S_1, TextSize::Sm),
            KeyValueDensity::Approval => (lengths::S_3, TextSize::Md),
        };
        // Approval keys are a step smaller than their values, as `KeyValueRow`'s.
        let approval = self.density == KeyValueDensity::Approval;
        let key_size = if approval { TextSize::Sm } else { size };
        let key_width = self
            .columns
            .width()
            .unwrap_or_else(|| widest_key(&self.rows, key_size, self.data_keys, window).ceil());
        let mut marks = self.row_marks.into_iter();
        let (data, data_keys, wrap) = (self.data, self.data_keys, self.wrap);
        let drop = if !data_keys && data.contains(&true) {
            data_baseline_drop(size, window)
        } else {
            0.0
        };
        let list = div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .text_scale(size)
            .when(!approval, |el| el.line_height(gpui::relative(1.5)))
            .children(self.rows.into_iter().zip(data).map(|((key, value), data)| {
                let key_cell = div()
                    .flex_none()
                    .w(px(key_width))
                    .text_color(colours::FG_MUTED.hsla())
                    .when(data_keys, |el| el.font_family(super::tone::DATA_FONT))
                    .when(approval, |el| el.text_scale(key_size))
                    .when(data && drop < 0.0, |el| el.pt(px(-drop)))
                    .child(text(key));
                let value_cell = div()
                    .min_w_0()
                    .flex_1()
                    .text_color(colours::FG.hsla())
                    .when(data, |el| el.font_family(super::tone::DATA_FONT))
                    .when(data && drop > 0.0, |el| el.pt(px(drop)));
                let value_cell = match value {
                    KeyValue::Text(value) => value_cell
                        .when(!wrap, |el| el.truncated(Truncate::End))
                        .child(text(value)),
                    KeyValue::Element(value) => value_cell.child(value),
                };
                mark(
                    marks.next().unwrap_or_else(|| "key-value-row".into()),
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(lengths::S_5))
                        .child(key_cell)
                        .child(value_cell),
                )
            }));
        mark("key-value-list", list).data(
            "density",
            match self.density {
                KeyValueDensity::Default => "default",
                KeyValueDensity::Compact => "compact",
                KeyValueDensity::Approval => "approval",
            },
        )
    }
}
