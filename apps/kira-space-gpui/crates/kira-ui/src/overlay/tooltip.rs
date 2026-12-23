//! Tooltips: one line of text, an optional muted details line and an optional shortcut chip.
//!
//! The hover behaviour (delay, placement, motion between tooltips) is `gpui-component`'s managed
//! `Tooltip`; `tooltip` hands it this card as content. `tooltip_card` draws the same card framed in
//! place, for the gallery and for a spec that reads a tooltip without hovering.

use gpui::{
    AnyElement, AnyView, App, Div, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, Role, SharedString, Stateful, Styled as _, Window,
    anchored, deferred, div, px,
};

use crate::mark::{Widget, mark, text};
use crate::overlay::surface::Surface as _;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths, numbers};

#[derive(IntoElement, Clone)]
pub struct TooltipCard {
    text: SharedString,
    details: Option<SharedString>,
    shortcut: Option<SharedString>,
    framed: bool,
}

pub fn tooltip_card(text: impl Into<SharedString>) -> TooltipCard {
    TooltipCard {
        text: text.into(),
        details: None,
        shortcut: None,
        framed: true,
    }
}

impl TooltipCard {
    #[must_use]
    pub fn details(mut self, details: impl Into<SharedString>) -> Self {
        self.details = Some(details.into());
        self
    }

    /// The printed chord that follows the text.
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// The text line, which names the element the card belongs to.
    pub fn label(&self) -> SharedString {
        self.text.clone()
    }

    fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }
}

impl RenderOnce for TooltipCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let body = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .text_scale(TextSize::Md)
            .child(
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
            .children(self.shortcut.map(|chord| {
                mark(
                    "tooltip-shortcut",
                    div()
                        .flex_none()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(chord)),
                )
            }));
        let body = if self.framed {
            body.px(px(lengths::S_2))
                .py(px(lengths::S_1))
                .floating_surface()
        } else {
            body
        };
        mark("tooltip", body)
            .data("slot", "tooltip-content")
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
            .child(
                deferred(
                    anchored()
                        .snap_to_window_with_margin(px(lengths::S_1))
                        .child(card),
                )
                .priority(numbers::Z_POPOVER as usize),
            )
            .into_any_element()
    });
    (control, tip)
}

/// `tooltip` for a card with a shortcut chip or details already set.
pub(crate) fn tooltip_of(card: TooltipCard) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| {
        let card = card.clone();
        gpui_component::tooltip::Tooltip::element(move |_, _| card.clone().unframed())
            .build(window, cx)
    }
}
