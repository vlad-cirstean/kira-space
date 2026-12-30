//! The button family: variants, sizes, outline tones, pending state and chord chip.
//!
//! gpui-component's `Button` takes its look from the theme's variant set and has no per-variant
//! border, outline tone or token hover recipe, so this draws the web's `buttonVariants` from
//! tokens.
//! The press seam is `press::pressable`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::Toggled;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, FocusHandle, FontWeight, Hsla, IntoElement, ParentElement as _,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

use super::kbd::{Chord, chip};
use super::press::{
    Face, FaceKind, Faced as _, Press, bounds_probe, focus_for, press_at, pressable,
};
use super::status::status_dot;
use super::tone::{TINT, Tone, tint};
use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::overlay::TooltipCard;
use crate::overlay::tooltip::{DelayedTooltip as _, tooltip_of};
use crate::overlay::tooltip::{focus_tipped, tip_column};
use crate::scale;
use crate::scale::{IconSize, Space};
use crate::style::{KiraStyle as _, TextSize, faded, sr_only};
use crate::tokens::{Colour, colours, lengths};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ButtonVariant {
    Ghost,
    Link,
    LinkMeta,
    /// A link in the muted text colour.
    LinkMuted,
    #[default]
    Toolbar,
    Dialog,
    DialogPrimary,
    DialogApprove,
    DialogDeny,
    DialogDanger,
    Title,
    /// The bordered trigger of a picker, as a select looks.
    Field,
}

impl ButtonVariant {
    /// The value of `data-variant`, as the web names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ghost => "ghost",
            Self::Link | Self::LinkMuted => "link",
            Self::LinkMeta => "link-meta",
            Self::Toolbar => "toolbar",
            Self::Dialog => "dialog",
            Self::DialogPrimary => "dialog-primary",
            Self::DialogApprove => "dialog-approve",
            Self::DialogDeny => "dialog-deny",
            Self::DialogDanger => "dialog-danger",
            Self::Title => "title",
            Self::Field => "field",
        }
    }

    fn is_link(self) -> bool {
        matches!(self, Self::Link | Self::LinkMeta | Self::LinkMuted)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ButtonSize {
    IconSm,
    /// An icon button as small as its glyph, inside a tab or a line of text.
    IconDense,
    #[default]
    Kira,
    /// `Kira` with the web's `px-1.5`, for a narrow pane's header.
    KiraSnug,
    /// `KiraSnug` as tall as a row: the web's `h-row gap-1 px-1.5`.
    KiraRow,
    KiraLg,
    KiraIcon,
    Status,
    Touch,
    TouchIcon,
    Inline,
    /// An inline button that fills its row, as "Show more" under a list.
    Row,
    /// A button that reads as a chip badge.
    Chip,
    Title,
    /// A module switcher tab: square, one step taller than the bar's other buttons.
    TitleTab,
    TitleLabelled,
}

impl ButtonSize {
    pub fn name(self) -> &'static str {
        match self {
            Self::IconSm => "icon-sm",
            Self::IconDense => "icon-dense",
            Self::Kira | Self::KiraSnug | Self::KiraRow => "kira",
            Self::KiraLg => "kira-lg",
            Self::KiraIcon => "kira-icon",
            Self::Status => "status",
            Self::Touch => "touch",
            Self::TouchIcon => "touch-icon",
            Self::Inline | Self::Row => "inline",
            Self::Chip => "chip",
            Self::Title | Self::TitleTab => "title",
            Self::TitleLabelled => "title-labelled",
        }
    }
}

/// The outline tone of a dialog button, or the text tone of a toolbar one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outline {
    Agent,
    Green,
    Amber,
    Red,
    Purple,
}

impl Outline {
    pub fn name(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Green => "green",
            Self::Amber => "amber",
            Self::Red => "red",
            Self::Purple => "purple",
        }
    }

    fn colour(self) -> Colour {
        match self {
            Self::Agent => colours::AGENT,
            Self::Green => colours::STATUS_GREEN,
            Self::Amber => colours::STATUS_AMBER,
            Self::Red => colours::ERROR,
            Self::Purple => colours::STATUS_VIOLET,
        }
    }
}

struct Look {
    text: Hsla,
    hover_text: Hsla,
    fill: Option<Hsla>,
    hover_fill: Option<Hsla>,
    border: Option<Hsla>,
}

impl Look {
    fn plain(text: Colour, hover_text: Colour, hover_fill: Option<Hsla>) -> Self {
        Self {
            text: text.hsla(),
            hover_text: hover_text.hsla(),
            fill: None,
            hover_fill,
            border: None,
        }
    }
}

/// The web's default button icon size.
const GLYPH: f32 = 13.0;

#[derive(IntoElement)]
pub struct ActionButton {
    content: Option<AnyElement>,
    small: bool,
    dot: Option<Tone>,
    testid: SharedString,
    label: Option<SharedString>,
    name: Option<SharedString>,
    icon: Option<SharedString>,
    icon_size: f32,
    variant: ButtonVariant,
    size: ButtonSize,
    outline: Option<Outline>,
    tone: Option<Tone>,
    pending: bool,
    disabled: bool,
    pressed: Option<bool>,
    expanded: Option<bool>,
    align_start: bool,
    bare: bool,
    ring: bool,
    shortcut: Option<Chord>,
    chip_mark: Option<SharedString>,
    on_press: Option<Press>,
    focus_key: Option<SharedString>,
    focus: Option<FocusHandle>,
    data: Vec<(SharedString, SharedString)>,
    tip: Option<TooltipCard>,
    drawn: Option<Rc<Cell<Bounds<Pixels>>>>,
}

/// The web's bordered field trigger of a menu: the value, then a chevron.
pub fn picker_trigger(id: impl Into<SharedString>, value: gpui::Div) -> ActionButton {
    let content = div()
        .flex()
        .flex_1()
        .items_center()
        .min_w_0()
        .gap_by(Space::S3)
        .child(value.flex_1().min_w_0().truncate())
        .child(
            div().flex_none().child(
                icon("chevron-down")
                    .sized(IconSize::Xs)
                    .ink(colours::FG_MUTED),
            ),
        );
    action_button(id)
        .content(content)
        .variant(ButtonVariant::Field)
        .size(ButtonSize::Kira)
}

/// A button whose test id is also its element id.
pub fn action_button(testid: impl Into<SharedString>) -> ActionButton {
    ActionButton {
        content: None,
        small: false,
        dot: None,
        testid: testid.into(),
        label: None,
        name: None,
        icon: None,
        icon_size: GLYPH,
        variant: ButtonVariant::default(),
        size: ButtonSize::default(),
        outline: None,
        tone: None,
        pending: false,
        disabled: false,
        pressed: None,
        expanded: None,
        align_start: false,
        bare: false,
        ring: false,
        shortcut: None,
        chip_mark: None,
        on_press: None,
        focus_key: None,
        focus: None,
        data: Vec::new(),
        tip: None,
        drawn: None,
    }
}

impl ActionButton {
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The accessible name of a button that draws only its icon.
    #[must_use]
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// A codicon name drawn before the label; an icon-only button names itself with `label`.
    #[must_use]
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// The icon's box, where the web twin draws another size than 13.
    #[must_use]
    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }

    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn outline(mut self, outline: Outline) -> Self {
        self.outline = Some(outline);
        self
    }

    /// The text tone of a toolbar button (`data-tone`).
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// An async action runs: the button is disabled, busy, and a spinner replaces its icon.
    #[must_use]
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A toggle button's state (`data-pressed`).
    #[must_use]
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// A button that opens and closes what follows it (`aria-expanded`).
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The chip's mark, where the default one would match a prefix selector for the button.
    #[must_use]
    pub fn chip_mark(mut self, mark: impl Into<SharedString>) -> Self {
        self.chip_mark = Some(mark.into());
        self
    }

    press_methods!();

    /// A press that is handed the button's drawn bounds: what it opens hangs under the button, by
    /// keyboard too.
    #[must_use]
    pub fn on_press_at(
        mut self,
        press: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let drawn = self.drawn.get_or_insert_default().clone();
        self.on_press = Some(press_at(drawn, press));
        self
    }

    /// Keeps `held` on the button's drawn bounds, for a command that opens what a press would.
    #[must_use]
    pub fn bounds_into(mut self, held: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.drawn = Some(held);
        self
    }

    /// The chord text shown after the label.
    #[must_use]
    pub fn shortcut(mut self, chord: impl Into<Chord>) -> Self {
        self.shortcut = Some(chord.into());
        self
    }

    /// A handle the caller holds, to focus this button from outside.
    #[must_use]
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// Shows the focus ring while it holds focus, however the focus got there.
    #[must_use]
    pub(crate) fn ring(mut self, ring: bool) -> Self {
        self.ring = ring;
        self
    }

    /// Words start at the left edge of a button stretched over its column.
    #[must_use]
    pub fn align_start(mut self) -> Self {
        self.align_start = true;
        self
    }

    /// No hairline box, as a raw web `<button class="border-0">`; the focus ring stays.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// A status dot in the top right corner, as the web button's `badge` slot draws.
    #[must_use]
    pub fn dot(mut self, tone: Tone) -> Self {
        self.dot = Some(tone);
        self
    }

    /// Small words in the regular weight, for a link beside a heading.
    #[must_use]
    pub fn small_text(mut self) -> Self {
        self.small = true;
        self
    }

    /// What the button draws after its icon and label. The caller names the button then.
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Variant, size and whether it takes presses, for a control built beside this one.
    pub(super) fn shape(&self) -> (ButtonVariant, ButtonSize, bool) {
        (self.variant, self.size, self.disabled || self.pending)
    }

    /// The chord the tooltip shows after its text.
    #[must_use]
    pub fn tip_chord(mut self, chord: impl Into<Chord>) -> Self {
        self.tip = self.tip.map(|card| card.shortcut(chord));
        self
    }

    /// The card shown when the pointer rests on the button.
    #[must_use]
    pub fn tooltip(mut self, card: TooltipCard) -> Self {
        self.tip = Some(card);
        self
    }

    fn look(&self) -> Look {
        let pressed = self.pressed.unwrap_or(false);
        let field = Some(colours::BG_INPUT.hsla());
        let mut look = match self.variant {
            ButtonVariant::Ghost => Look::plain(colours::FG, colours::FG, field),
            ButtonVariant::Field => Look {
                fill: Some(colours::BG_INPUT.hsla()),
                border: Some(colours::BORDER.hsla()),
                ..Look::plain(colours::FG, colours::FG, None)
            },
            ButtonVariant::Link => Look::plain(colours::ACCENT, colours::ACCENT, None),
            ButtonVariant::LinkMeta | ButtonVariant::LinkMuted => {
                Look::plain(colours::FG_MUTED, colours::FG_MUTED, None)
            }
            ButtonVariant::Toolbar => {
                let mut look = Look::plain(colours::FG_MUTED, colours::FG, field);
                if pressed {
                    look.text = colours::FG.hsla();
                    look.fill = field;
                }
                if let Some(tone) = self.tone {
                    look.text = tone.colour().hsla();
                    look.hover_text = look.text;
                }
                look
            }
            ButtonVariant::Dialog => {
                let mut look = Look::plain(colours::FG, colours::FG, field);
                look.border = Some(if pressed {
                    colours::SELECT_EDGE.hsla()
                } else {
                    colours::BORDER.hsla()
                });
                if pressed {
                    look.fill = Some(colours::SELECT.hsla());
                }
                look
            }
            ButtonVariant::DialogPrimary => {
                let mut look = Look::plain(colours::FG, colours::FG, None);
                look.border = Some(colours::ACCENT.hsla());
                look.hover_fill = Some(tint(colours::ACCENT, TINT));
                look
            }
            ButtonVariant::DialogApprove => Self::outlined(colours::OK),
            ButtonVariant::DialogDeny | ButtonVariant::DialogDanger => {
                Self::outlined(colours::ERROR)
            }
            ButtonVariant::Title => {
                let mut look = Look::plain(colours::FG_MUTED, colours::FG_MUTED, field);
                if pressed {
                    look.text = colours::FG.hsla();
                    look.fill = Some(colours::BG_ELEVATED.hsla());
                }
                look
            }
        };
        // The web fills an open ghost or toolbar trigger.
        if self.expanded == Some(true)
            && matches!(self.variant, ButtonVariant::Ghost | ButtonVariant::Toolbar)
        {
            look.text = colours::FG.hsla();
            look.fill = field;
        }
        if let Some(outline) = self.outline {
            let colour = outline.colour();
            match self.variant {
                ButtonVariant::Dialog => {
                    look.text = colour.hsla();
                    look.hover_text = look.text;
                    look.border = Some(colour.hsla());
                }
                ButtonVariant::Toolbar => {
                    look.text = colour.hsla();
                    look.hover_text = look.text;
                }
                _ => {}
            }
        }
        look
    }

    fn outlined(colour: Colour) -> Look {
        Look {
            text: colour.hsla(),
            hover_text: colour.hsla(),
            fill: None,
            hover_fill: Some(tint(colour, TINT)),
            border: Some(colour.hsla()),
        }
    }
}

impl RenderOnce for ActionButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look();
        let focus = match &self.focus {
            Some(focus) => focus.clone(),
            None => focus_for(self.focus_key.as_ref().unwrap_or(&self.testid), window, cx),
        };
        let disabled = self.disabled || self.pending;
        let label = self.label.clone();
        let size = self.size;
        let mut el = pressable(self.testid.clone(), &focus, disabled, self.on_press.clone())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .radius_sm()
            .border_1()
            .border_color(look.border.unwrap_or_default())
            .text_color(look.text)
            .font_weight(
                if self.small
                    || matches!(self.variant, ButtonVariant::LinkMeta | ButtonVariant::Field)
                    || matches!(size, ButtonSize::Chip | ButtonSize::Status)
                {
                    FontWeight::NORMAL
                } else {
                    FontWeight::MEDIUM
                },
            )
            .text_scale(match (self.variant, size) {
                _ if self.small => TextSize::Sm,
                (ButtonVariant::LinkMeta, _) | (_, ButtonSize::Status | ButtonSize::Chip) => {
                    TextSize::Sm
                }
                (_, ButtonSize::Touch | ButtonSize::TouchIcon) => TextSize::Lg,
                _ => TextSize::Md,
            })
            .when(self.align_start, |el| el.justify_start())
            .when(self.bare, |el| el.border_0())
            .when(self.ring && focus.is_focused(window), |el| {
                el.border_color(colours::FOCUS.hsla())
            });
        el = match size {
            ButtonSize::IconSm => el.size(px(lengths::ROW_HEIGHT)),
            ButtonSize::IconDense => el.size(px(scale::DENSE_BOX)),
            ButtonSize::Kira => el
                .h(px(lengths::CONTROL_H))
                .gap(px(lengths::S_3))
                .px(px(lengths::S_5)),
            ButtonSize::KiraSnug => el
                .h(px(lengths::CONTROL_H))
                .gap(px(lengths::S_3))
                .px(px(lengths::S_3)),
            ButtonSize::KiraRow => el
                .h(px(lengths::ROW_HEIGHT))
                .gap(px(lengths::S_2))
                .px(px(lengths::S_3)),
            ButtonSize::KiraLg => el
                .h(px(lengths::CONTROL_H_LG))
                .gap(px(lengths::S_3))
                .px(px(lengths::S_5)),
            ButtonSize::KiraIcon => el.size(px(lengths::CONTROL_H)),
            ButtonSize::Status => el
                .h(px(lengths::CONTROL_H_SM))
                .gap(px(lengths::S_2))
                .px(px(lengths::S_3)),
            ButtonSize::Touch => el.h(px(lengths::TOUCH_TARGET)).px(px(lengths::S_6)),
            ButtonSize::TouchIcon => el.size(px(lengths::TOUCH_TARGET)),
            ButtonSize::Inline => el.gap(px(lengths::S_2)),
            ButtonSize::Row => el.w_full().px(px(lengths::S_4)).py(px(lengths::S_1)),
            ButtonSize::Chip => el
                .h(px(lengths::CONTROL_H_SM))
                .gap(px(lengths::S_2))
                .px(px(lengths::S_2)),
            ButtonSize::Title => el.size(px(lengths::H_SM)),
            ButtonSize::TitleTab => el.size(px(lengths::CONTROL_H_LG)),
            ButtonSize::TitleLabelled => el
                .h(px(lengths::H_SM))
                .gap(px(lengths::S_2))
                .px(px(lengths::S_2)),
        };
        if let Some(expanded) = self.expanded {
            el = el.role(gpui::Role::Button).aria_expanded(expanded);
        }
        if self.variant == ButtonVariant::Field {
            el = el.px(px(lengths::S_4));
        }
        if let Some(fill) = look.fill {
            el = el.bg(fill);
        }
        if self.variant == ButtonVariant::LinkMeta {
            el = el.underline().text_decoration_color(colours::BORDER.hsla());
        }
        let face = if self.variant.is_link() {
            Face::new(FaceKind::Link)
        } else {
            Face::new(FaceKind::Control)
        };
        // A pressed or open button keeps the fill its variant gave it, so `selected` stays unset.
        el = el.face(
            face.disabled(disabled)
                .hover(look.hover_fill)
                .hover_ink(look.hover_text),
        );
        // A square button with an icon draws no words; `label` still names it.
        let icon_only = self.icon.is_some()
            && matches!(
                size,
                ButtonSize::IconSm
                    | ButtonSize::IconDense
                    | ButtonSize::KiraIcon
                    | ButtonSize::TouchIcon
                    | ButtonSize::Title
            );
        // The status bar draws its glyphs one smaller.
        let glyph_size = if self.size == ButtonSize::Status && self.icon_size == GLYPH {
            f32::from(IconSize::Xs.px())
        } else if self.size == ButtonSize::IconDense && self.icon_size == GLYPH {
            lengths::T_LG
        } else {
            self.icon_size
        };
        if self.pending {
            el = el.child(icon("loading").spinning(true).size(glyph_size));
        } else if let Some(name) = self.icon {
            el = el.child(icon(name).size(glyph_size));
        }
        if let Some(label) = label.clone().filter(|_| !icon_only) {
            el = el.child(text(label));
        }
        el = el.children(self.content);
        if let Some(drawn) = self.drawn {
            el = el.relative().child(bounds_probe(drawn));
        }
        if let Some(tone) = self.dot {
            let dot = status_dot(tone, false, None);
            el = el.relative().child(
                div()
                    .absolute()
                    .top(px(lengths::S_1))
                    .right(px(lengths::S_1))
                    .child(dot),
            );
        }
        let aria = self
            .shortcut
            .as_ref()
            .or(self.tip.as_ref().and_then(TooltipCard::chord_of))
            .and_then(|chord| chord.aria.clone());
        if let Some(chord) = self.shortcut {
            if !icon_only {
                // The gap is paint only; the button's text needs its own, as the web's has.
                el = el.child(sr_only(" "));
            }
            let mark = self.chip_mark.clone();
            let mark = mark.unwrap_or_else(|| format!("{}-shortcut", self.testid).into());
            el = el.child(chip(mark, chord));
        }
        let widget = Widget {
            disabled,
            role: Some(gpui::Role::Button),
            label: self.name.or(label),
            checked: self
                .pressed
                .map(|on| if on { Toggled::True } else { Toggled::False }),
            ..Widget::default()
        };
        let mut tip = None;
        let tipped = self.tip.is_some();
        if let Some(card) = self.tip {
            let card = card.owner(self.testid.clone());
            el = el.delayed_tooltip(tooltip_of(card.clone()));
            (el, tip) = focus_tipped(el, card, &focus, window, cx);
        }
        // Marked with the element itself where it can be: an `AnyElement` hides what the element
        // states, such as `aria-expanded`, from the mark.
        macro_rules! finish {
            ($element:expr) => {{
                let mut marked = mark(self.testid, $element)
                    .variant(self.variant.name())
                    .data("size", size.name())
                    .focus(&focus)
                    .widget(widget);
                if disabled {
                    marked = marked.alpha(DISABLED_ALPHA);
                }
                if let Some(outline) = self.outline {
                    marked = marked.data("outline", outline.name());
                }
                if let Some(tone) = self.tone {
                    marked = marked.tone(tone.name());
                }
                if self.pending {
                    marked = marked.data("busy", "true");
                }
                if let Some(pressed) = self.pressed {
                    marked = marked.flag("pressed", pressed);
                }
                if let Some(aria) = aria {
                    marked = marked.data("keyshortcuts", aria);
                }
                // The web's button carries this slot unless its caller names another.
                if !self.data.iter().any(|(name, _)| name == "slot") {
                    marked = marked.data("slot", "button");
                }
                for (name, value) in self.data {
                    marked = marked.data(&name, value);
                }
                marked.into_any_element()
            }};
        }
        let marked = if disabled {
            finish!(faded_if(el, disabled))
        } else {
            finish!(el)
        };
        if !tipped {
            return marked;
        }
        let column = tip_column(marked, tip);
        if disabled {
            // The web hovers a disabled button through a wrapper; specs find it by this slot.
            return mark("tooltip-trigger", column)
                .data("slot", "tooltip-trigger")
                .into_any_element();
        }
        column.into_any_element()
    }
}

/// A disabled control draws at half alpha, as the web's `disabled:opacity-50`.
pub(crate) fn faded_if<E: gpui::Styled + IntoElement>(el: E, disabled: bool) -> impl IntoElement {
    if disabled {
        faded(el, DISABLED_ALPHA).into_any_element()
    } else {
        el.into_any_element()
    }
}

/// `disabled:opacity-50`.
pub const DISABLED_ALPHA: f32 = 0.5;
