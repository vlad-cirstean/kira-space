//! Tooltips: one line of text, an optional muted details line and an optional shortcut chip.
//!
//! The hover behaviour (delay, placement, motion between tooltips) is `gpui-component`'s managed
//! `Tooltip`; `tooltip` hands it this card as content. `tooltip_card` draws the same card in
//! place, for the gallery and for a spec that reads a tooltip without hovering.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Anchor, AnyElement, AnyView, App, AppContext as _, Bounds, Context, Div, ElementId,
    FocusHandle, FontWeight, Global, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, RenderOnce, Role, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled as _, Window, div, point, px,
};

use crate::ThumbsOf as _;
use crate::controls::Chord;
use crate::controls::{BadgeVariant, DATA_FONT, badge};
use crate::mark::{Widget, mark, text};
use crate::overlay::float::{Order, anchored_at, raised, snapped};
use crate::overlay::surface::Surface as _;
use crate::scale::HAIRLINE;
use crate::scale::Height;
use crate::scale::TOOLTIP_ATTRIBUTE_MAX_W;
use crate::scale::Width;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// The web `AttributeTooltip`'s structured half: what a column or field is, under its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    /// The type name beside the title.
    pub meta: Option<SharedString>,
    pub tags: Vec<SharedString>,
    pub body: Option<SharedString>,
    /// A labelled block below a rule.
    pub note: Option<(SharedString, SharedString)>,
}

impl Attribute {
    /// The card as plain lines under `title`: the trigger's `data-kira-tip` and its name.
    pub fn plain(&self, title: &str) -> String {
        let note = self.note.iter().flat_map(|(label, note)| [label, note]);
        [title]
            .into_iter()
            .chain(
                self.meta
                    .iter()
                    .chain(&self.tags)
                    .chain(&self.body)
                    .chain(note)
                    .map(SharedString::as_ref),
            )
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The web `TooltipProvider`'s open delay.
const SHOW_DELAY: Duration = Duration::from_millis(400);

/// A hover card after the app's own delay, not GPUI's.
pub trait DelayedTooltip: StatefulInteractiveElement {
    #[must_use]
    fn delayed_tooltip(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        let element = self.interactivity();
        element.tooltip_show_delay(SHOW_DELAY);
        element.tooltip(build);
        self
    }
}

impl<E: StatefulInteractiveElement> DelayedTooltip for E {}

/// `el.delayed_card(hover_card(..))`: the app's delay, and a card the pointer can enter.
pub trait DelayedCard: StatefulInteractiveElement {
    #[must_use]
    fn delayed_card(mut self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        let element = self.interactivity();
        element.tooltip_show_delay(SHOW_DELAY);
        element.hoverable_tooltip(build);
        // GPUI keeps a hoverable card through a press on its trigger.
        element.on_mouse_down(MouseButton::Left, |_, window, _| {
            cover();
            window.refresh();
        });
        self
    }
}

impl<E: StatefulInteractiveElement> DelayedCard for E {}

/// `child` in `body` under a hover card, its text also kept as `data-kira-tip`.
pub fn tipped(
    id: impl Into<ElementId>,
    testid: &'static str,
    tip: impl Into<SharedString>,
    body: Div,
    child: impl IntoElement,
) -> AnyElement {
    let tip = tip.into();
    let body = body
        .id(id)
        .delayed_tooltip(tooltip_of(tooltip_card(tip.clone())))
        .child(child);
    mark(testid, body).data("kira-tip", tip).into_any_element()
}

/// The width the hint of a detailed card wraps at.
const HINT_MAX_W: f32 = 280.0;

/// The pointer height under which a one-line card, then a detailed one, opens below.
const TIP_ROOM: f32 = 64.0;
const TIP_DETAIL_ROOM: f32 = 200.0;

#[derive(IntoElement, Clone)]
pub struct TooltipCard {
    /// Drawn as a details card even with a title alone.
    titled: bool,
    text: SharedString,
    rows: Vec<(SharedString, SharedString)>,
    blocks: Vec<(SharedString, Rc<dyn Fn() -> AnyElement>)>,
    hint: Option<SharedString>,
    body: Option<Rc<dyn Fn() -> AnyElement>>,
    details: Option<SharedString>,
    attribute: Option<Attribute>,
    shortcut: Option<Chord>,
    testid: &'static str,
    owner: Option<SharedString>,
}

// The card holds closures, so it names its text only.
impl std::fmt::Debug for TooltipCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("TooltipCard").field(&self.text).finish()
    }
}

pub fn tooltip_card(text: impl Into<SharedString>) -> TooltipCard {
    TooltipCard {
        text: text.into(),
        rows: Vec::new(),
        titled: false,
        blocks: Vec::new(),
        hint: None,
        body: None,
        details: None,
        attribute: None,
        shortcut: None,
        testid: "tooltip",
        owner: None,
    }
}

impl TooltipCard {
    /// The test id of the control the card describes: the card's `data-for`.
    #[must_use]
    pub(crate) fn owner(mut self, owner: impl Into<SharedString>) -> Self {
        self.owner = Some(owner.into());
        self
    }

    #[must_use]
    pub fn details(mut self, details: impl Into<SharedString>) -> Self {
        self.details = Some(details.into());
        self
    }

    /// Draws the web `AttributeTooltip` layout; the text is its title.
    #[must_use]
    pub fn attribute(mut self, attribute: Attribute) -> Self {
        self.attribute = Some(attribute);
        self
    }

    fn attribute_column(&self, attribute: &Attribute) -> AnyElement {
        let muted = colours::FG_MUTED.hsla();
        let header = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(lengths::S_3))
            .child(mark(
                "tooltip-title",
                div()
                    .font_family(DATA_FONT)
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.text.clone())),
            ))
            .children(attribute.meta.clone().map(|meta| {
                mark(
                    "tooltip-meta",
                    div()
                        .font_family(DATA_FONT)
                        .text_scale(TextSize::Sm)
                        .child(text(meta)),
                )
            }));
        let tags = (!attribute.tags.is_empty()).then(|| {
            let chips = attribute.tags.iter().map(|tag| {
                badge("tooltip-tag")
                    .variant(BadgeVariant::Chip)
                    .edge(colours::BORDER.hsla())
                    .data_font(true)
                    .label(tag.clone())
            });
            mark(
                "tooltip-tags",
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(lengths::S_2))
                    .children(chips),
            )
        });
        let note = attribute.note.clone().map(|(label, note)| {
            let column = div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .border_t_1()
                .border_color(colours::BORDER.hsla())
                .pt(px(lengths::S_3))
                .text_scale(TextSize::Sm)
                .child(mark(
                    "tooltip-note-label",
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(text(label)),
                ))
                .child(mark("tooltip-note-text", div().child(text(note))));
            mark("tooltip-note", column)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .max_w(px(TOOLTIP_ATTRIBUTE_MAX_W))
            .child(mark("tooltip-header", header))
            .children(tags)
            .children(
                attribute
                    .body
                    .clone()
                    .map(|body| mark("tooltip-body", div().text_color(muted).child(text(body)))),
            )
            .children(note)
            .into_any_element()
    }

    /// The mark of a card a spec tells apart from plain tooltips.
    #[must_use]
    pub fn testid(mut self, testid: &'static str) -> Self {
        self.testid = testid;
        self
    }

    pub(crate) fn chord_of(&self) -> Option<&Chord> {
        self.shortcut.as_ref()
    }

    /// The printed chord that follows the text.
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<Chord>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// A label and value line. With rows, a hint or a body, the text is the card's title.
    #[must_use]
    pub fn row(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.rows.push((label.into(), value.into()));
        self
    }

    /// A label beside a value of its own, after the rows; labels share one column.
    #[must_use]
    pub fn block(
        mut self,
        label: impl Into<SharedString>,
        value: impl Fn() -> AnyElement + 'static,
    ) -> Self {
        self.blocks.push((label.into(), Rc::new(value)));
        self
    }

    /// The muted line under everything else.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Content of its own between the rows and the hint, drawn at each show.
    #[must_use]
    pub fn body(mut self, body: impl Fn() -> AnyElement + 'static) -> Self {
        self.body = Some(Rc::new(body));
        self
    }

    /// The details card even when only its title is known.
    #[must_use]
    pub fn titled(mut self) -> Self {
        self.titled = true;
        self
    }

    fn detailed(&self) -> bool {
        self.titled
            || !self.rows.is_empty()
            || !self.blocks.is_empty()
            || self.hint.is_some()
            || self.body.is_some()
    }

    /// Title, rows, body and hint in one column.
    fn column(&self) -> AnyElement {
        let muted = colours::FG_MUTED.hsla();
        let line = |(label, value): &(SharedString, SharedString)| {
            mark(
                "tooltip-details-row",
                div()
                    .flex()
                    .justify_between()
                    .gap(px(lengths::S_5))
                    .child(div().text_color(muted).child(text(label.clone())))
                    .child(div().child(text(value.clone()))),
            )
            .data("label", label.clone())
        };
        let block = |(label, value): &(SharedString, Rc<dyn Fn() -> AnyElement>)| {
            mark(
                "tooltip-details-row",
                div()
                    .flex()
                    .gap(px(lengths::S_5))
                    .child(
                        div().wide(Width::W24).text_color(muted).child(
                            mark("tooltip-details-term", div().child(text(label.clone())))
                                .role(gpui::Role::Term, label.clone()),
                        ),
                    )
                    .child(value()),
            )
            .data("label", label.clone())
        };
        let title = (!self.text.is_empty()).then(|| {
            let title = mark(
                "tooltip-details-title",
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.text.clone())),
            );
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(lengths::S_5))
                .child(title)
                .children(self.shortcut.clone().map(shortcut_mark))
        });
        let ruled = title.is_some() && !(self.rows.is_empty() && self.blocks.is_empty());
        let rule = ruled.then(|| div().h(px(HAIRLINE)).bg(colours::BORDER.hsla()));
        let column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .children(title)
            .children(rule)
            .children(self.rows.iter().map(line))
            .children(self.blocks.iter().map(block))
            .children(self.body.as_ref().map(|body| body()))
            .children(self.hint.clone().map(|hint| {
                mark(
                    "tooltip-details-hint",
                    div()
                        .max_w(px(HINT_MAX_W))
                        .text_scale(TextSize::Sm)
                        .text_color(muted)
                        .child(text(hint)),
                )
            }));
        mark("tooltip-details", column).into_any_element()
    }

    /// The text line, which names the element the card belongs to.
    pub fn label(&self) -> SharedString {
        self.text.clone()
    }
}

fn shortcut_mark(chord: Chord) -> impl IntoElement {
    let key = chord.key();
    mark(
        "tooltip-shortcut",
        div()
            .flex_none()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(chord.text)),
    )
    .data("shortcut", key)
}

impl RenderOnce for TooltipCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        // The web pads a card of details alike on all sides, a plain one tighter above and below.
        let detailed = self.attribute.is_some() || self.detailed();
        let body = if let Some(attribute) = &self.attribute {
            div()
                .text_scale(TextSize::Md)
                .child(self.attribute_column(attribute))
        } else if self.detailed() {
            div().text_scale(TextSize::Md).child(self.column())
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_3))
                .text_scale(TextSize::Md)
                // A card of a chord alone has no words, so no gap before the chord.
                .when(!self.text.is_empty() || self.details.is_some(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(mark("tooltip-text", div().child(text(self.text.clone()))))
                            .children(self.details.map(|details| {
                                mark(
                                    "tooltip-details",
                                    div()
                                        .text_scale(TextSize::Sm)
                                        .text_color(colours::FG_MUTED.hsla())
                                        .child(text(details)),
                                )
                            })),
                    )
                })
                .children(self.shortcut.map(shortcut_mark))
        };
        let body = body
            .px(px(lengths::S_4))
            .py(px(if detailed { lengths::S_4 } else { lengths::S_2 }))
            .floating_surface();
        let mut card = mark(self.testid, body);
        if let Some(owner) = self.owner {
            card = card.data("for", owner);
        }
        card.data("slot", "tooltip-content")
            .variant("default")
            .widget(Widget {
                role: Some(Role::Tooltip),
                label: Some(self.text),
                ..Widget::default()
            })
    }
}

/// The builder for `StatefulInteractiveElement::tooltip`: `el.tooltip(tooltip("Copy", None))`.
pub fn tooltip(
    text: impl Into<SharedString>,
    details: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let mut card = tooltip_card(text);
    if let Some(details) = details {
        card = card.details(details);
    }
    tooltip_of(card)
}

/// The chords a dialog's header X shows, set where the shortcut table is bound.
pub struct DismissChords {
    pub cancel: Chord,
    /// A prompt hides instead of cancelling.
    pub hide: Chord,
}

impl Global for DismissChords {}

/// A control focused without the keyboard, whose card stays away until the focus leaves.
pub(crate) struct QuietFocus(pub(crate) Option<FocusHandle>);

impl Global for QuietFocus {}

/// The card under a focused control. A press that focused it keeps the card away, and Escape
/// hides it until the focus leaves. Lay `control` out as the caller would without a tip.
pub(crate) fn focus_tipped(
    control: Stateful<Div>,
    card: TooltipCard,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Option<AnyElement>) {
    let quiet = window.use_keyed_state(ElementId::from(focus), cx, |_, _| false);
    let focused = focus.is_focused(window);
    if !focused {
        quiet.update(cx, |quiet, _| *quiet = false);
    } else if cx
        .try_global::<QuietFocus>()
        .is_some_and(|held| held.0.as_ref() == Some(focus))
    {
        cx.set_global(QuietFocus(None));
        quiet.update(cx, |quiet, _| *quiet = true);
    }
    let shown = focused && !*quiet.read(cx);
    let pressed = quiet.clone();
    let control = control
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            pressed.update(cx, |quiet, _| *quiet = true);
        })
        .on_key_down(move |event, _, cx| {
            if shown && event.keystroke.key == "escape" {
                cx.stop_propagation();
                quiet.update(cx, |quiet, cx| {
                    *quiet = true;
                    cx.notify();
                });
            }
        });
    let tip = shown.then(|| {
        div()
            .absolute()
            .top_full()
            .left_0()
            .child(raised(Order::Tip, snapped(px(lengths::S_1)).child(card)))
            .into_any_element()
    });
    (control, tip)
}

/// The control beside its focus card. A column of one keeps the control's size in any row or
/// column.
pub(crate) fn tip_column(control: AnyElement, tip: Option<AnyElement>) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .child(control)
        .children(tip)
}

/// A control with its card at hover and at keyboard focus, for a caller that draws with no window.
#[derive(IntoElement)]
pub struct FocusCarded {
    control: Stateful<Div>,
    card: TooltipCard,
    focus: FocusHandle,
    finish: Box<dyn FnOnce(Stateful<Div>) -> AnyElement>,
}

/// `control` under `card` as [`FocusCarded`]; `finish` marks the control once the card is on it.
pub fn focus_carded(
    control: Stateful<Div>,
    card: TooltipCard,
    focus: &FocusHandle,
    finish: impl FnOnce(Stateful<Div>) -> AnyElement + 'static,
) -> FocusCarded {
    FocusCarded {
        control,
        card,
        focus: focus.clone(),
        finish: Box::new(finish),
    }
}

impl RenderOnce for FocusCarded {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let control = self.control.delayed_tooltip(tooltip_of(self.card.clone()));
        let (control, tip) = focus_tipped(control, self.card, &self.focus, window, cx);
        tip_column((self.finish)(control), tip)
    }
}

thread_local! {
    /// Layers opened on the UI thread. GPUI shows and keeps a hover card by its control's bounds
    /// alone, so a card of a trigger drawn before the latest layer draws nothing.
    static COVERS: Cell<u64> = const { Cell::new(0) };
}

/// Drops the hover cards of what is drawn now; a layer calls it as it opens.
pub(crate) fn cover() {
    COVERS.set(COVERS.get() + 1);
}

/// Whether the Escape listener that hides hover cards is installed.
struct EscapeHides;

impl Global for EscapeHides {}

/// An Escape hides the cards too, and goes on to whatever else it closes.
fn hide_on_escape(cx: &mut App) {
    if cx.has_global::<EscapeHides>() {
        return;
    }
    cx.set_global(EscapeHides);
    cx.observe_keystrokes(|event, window, _| {
        if event.keystroke.key == "escape" {
            cover();
            window.refresh();
        }
    })
    .detach();
}

/// A tooltip card at a point of the window, its bottom left corner there: a hint for something
/// that is not one element, such as a link in painted text or a tab being dragged off.
pub fn pointed_tip(card: TooltipCard, at: Point<Pixels>) -> AnyElement {
    raised(
        Order::Tip,
        anchored_at(at, Anchor::BottomLeft, px(lengths::S_1)).child(card),
    )
    .into_any_element()
}

type CardBody = dyn Fn(&mut Window, &mut App) -> AnyElement;

/// The hover card of [`DelayedCard::delayed_card`]: `body` in a surface `width` wide that scrolls
/// past `max_height`. It opens at the pointer, where GPUI can tell that the pointer is in it.
pub fn hover_card(
    testid: &'static str,
    width: Width,
    max_height: Height,
    body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let drawn = COVERS.get();
    let body: Rc<CardBody> = Rc::new(body);
    move |_, cx| {
        hide_on_escape(cx);
        let body = body.clone();
        cx.new(|_| HoverCardView {
            testid,
            width,
            max_height,
            body,
            drawn,
            scroll: ScrollHandle::new(),
        })
        .into()
    }
}

struct HoverCardView {
    testid: &'static str,
    width: Width,
    max_height: Height,
    body: Rc<CardBody>,
    drawn: u64,
    scroll: ScrollHandle,
}

impl Render for HoverCardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if COVERS.get() != self.drawn {
            return gpui::Empty.into_any_element();
        }
        let surface = div()
            .id(self.testid)
            .flex()
            .flex_col()
            .w(self.width.px())
            .max_h(self.max_height.px())
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(lengths::S_4))
            .floating_surface()
            .text_scale(TextSize::Md)
            .occlude()
            .child((self.body)(window, cx))
            .thumbs_of(&self.scroll);
        mark(self.testid, surface)
            .data("slot", "hover-card-content")
            .widget(Widget {
                role: Some(Role::Tooltip),
                ..Widget::default()
            })
            .scroll(&self.scroll)
            .into_any_element()
    }
}

/// `tooltip` for a card with a shortcut chip or details already set.
pub fn tooltip_of(card: TooltipCard) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    // Read as the trigger is drawn: the card is built later, maybe after a dialog opened.
    let drawn = COVERS.get();
    move |window, cx| {
        hide_on_escape(cx);
        let card = card.clone();
        let detailed = !card.rows.is_empty() || !card.blocks.is_empty() || card.body.is_some();
        let room = if detailed { TIP_DETAIL_ROOM } else { TIP_ROOM };
        let frame = framed(card, drawn);
        // The web opens above its trigger and flips down where the window leaves no room.
        let at = window.mouse_position();
        if at.y < px(room) {
            return frame.build(window, cx);
        }
        let view = frame.m_0().build(window, cx);
        let at = point(at.x, at.y - px(lengths::S_5));
        let corner = Anchor::BottomCenter;
        cx.new(|_| PlacedTip { view, at, corner }).into()
    }
}

/// `tooltip_of` for a detailed card under its trigger, left edges level, as the web's
/// `side="bottom" align="start"`; above it for a trigger in the window's lower half. The caller
/// keeps `trigger` at the element's painted bounds.
pub fn tooltip_below(
    card: TooltipCard,
    trigger: Rc<Cell<Bounds<Pixels>>>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let drawn = COVERS.get();
    move |window, cx| {
        hide_on_escape(cx);
        let view = framed(card.clone(), drawn).m_0().build(window, cx);
        let held = trigger.get();
        let low = held.center().y > window.viewport_size().height / 2.0;
        let (at, corner) = if low {
            (held.origin, Anchor::BottomLeft)
        } else {
            (held.bottom_left(), Anchor::TopLeft)
        };
        cx.new(|_| PlacedTip { view, at, corner }).into()
    }
}

/// The component's tooltip around `card`, which draws its own frame, so that covered it leaves
/// none behind.
fn framed(card: TooltipCard, drawn: u64) -> gpui_component::tooltip::Tooltip {
    gpui_component::tooltip::Tooltip::element(move |_, _| {
        (COVERS.get() == drawn)
            .then(|| card.clone())
            .map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
    })
    .bg(gpui::transparent_black())
    .border_0()
    .p_0()
    // The wrapper follows the pointer; this keeps the card clear of its trigger.
    .py(px(lengths::S_2))
    .shadow_none()
}

/// A tooltip with its `corner` at `at`, held inside the window. The anchor sits outside the
/// component's frame, which clips content moved out of its own box.
struct PlacedTip {
    view: AnyView,
    at: Point<Pixels>,
    corner: Anchor,
}

impl Render for PlacedTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        anchored_at(self.at, self.corner, px(lengths::S_4)).child(self.view.clone())
    }
}
