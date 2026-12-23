//! Tooltips: one line of text, an optional muted details line and an optional shortcut chip.
//!
//! The hover behaviour (delay, placement, motion between tooltips) is `gpui-component`'s managed
//! `Tooltip`; `tooltip` hands it this card as content. `tooltip_card` draws the same card framed in
//! place, for the gallery and for a spec that reads a tooltip without hovering.

use gpui::{
    AnyView, App, IntoElement, ParentElement as _, RenderOnce, Role, SharedString, Styled as _,
    Window, div, px,
};

use crate::mark::{Widget, mark, text};
use crate::overlay::surface::Surface as _;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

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
        mark("tooltip", body).widget(Widget {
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

/// `tooltip` for a card with a shortcut chip or details already set.
pub(crate) fn tooltip_of(card: TooltipCard) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| {
        let card = card.clone();
        gpui_component::tooltip::Tooltip::element(move |_, _| card.clone().unframed())
            .build(window, cx)
    }
}
