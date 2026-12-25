//! The labelled field: label, control, description and errors.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::input::error_text;
use crate::controls::{Tone, status_dot};
use crate::mark::{caps, mark, text};
use crate::overlay::{tooltip_card, tooltip_of};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Orientation {
    #[default]
    Vertical,
    Horizontal,
    /// Label column beside the control, or stacked while `narrow`: GPUI has no container query, so
    /// the caller passes the width test.
    Responsive,
}

impl Orientation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
            Self::Responsive => "responsive",
        }
    }
}

fn heading_text(label: SharedString) -> gpui::Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_SUBTLE.hsla())
        .child(caps(label))
}

/// The heading of a section of rows: small capitals on a row of its own.
pub fn section_heading(label: impl Into<SharedString>) -> gpui::Div {
    heading_text(label.into())
        .flex()
        .items_center()
        .h(px(lengths::CONTROL_H_SM))
        .px(px(lengths::S_3))
}

/// The legend over a set of fields.
pub fn field_legend(label: impl Into<SharedString>) -> gpui::Div {
    heading_text(label.into()).pt(px(lengths::S_2))
}

/// Width of the label column of a responsive field (`7.5rem` at the default size).
const LABEL_COLUMN: f32 = 120.0;

#[derive(IntoElement)]
pub struct Field {
    label: Option<SharedString>,
    required: bool,
    description: Option<SharedString>,
    errors: Vec<SharedString>,
    orientation: Orientation,
    narrow: bool,
    changed: Option<SharedString>,
    key: Option<SharedString>,
    children: Vec<AnyElement>,
}

pub fn field(label: impl Into<SharedString>) -> Field {
    Field {
        label: Some(label.into()),
        required: false,
        description: None,
        errors: Vec::new(),
        orientation: Orientation::Vertical,
        narrow: false,
        changed: None,
        key: None,
        children: Vec::new(),
    }
}

impl Field {
    #[must_use]
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    #[must_use]
    pub fn narrow(mut self, narrow: bool) -> Self {
        self.narrow = narrow;
        self
    }

    /// The value differs from the saved one: a warn dot after the label, the web's `EditField`.
    /// `name` is what the dot and its tooltip say.
    #[must_use]
    pub fn changed(mut self, name: impl Into<SharedString>) -> Self {
        self.changed = Some(name.into());
        self
    }

    /// Keys the changed dot's tooltip, for fields that share a label.
    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Adds the required marker after the label.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.errors.push(error.into());
        self
    }
}

impl gpui::ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let key = self.key.or_else(|| self.label.clone()).unwrap_or_default();
        let changed = self.changed.map(|name| {
            div()
                .id(SharedString::from(format!("{key}-changed")))
                .child(status_dot(Tone::Warn, false, Some(name.clone())))
                .tooltip(tooltip_of(tooltip_card(name)))
        });
        let label = self.label.map(|label| {
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .text_color(colours::FG_MUTED.hsla())
                .font_weight(FontWeight::MEDIUM)
                .child(text(label))
                .children(
                    self.required
                        .then(|| div().text_color(colours::ERROR.hsla()).child(text("*"))),
                )
                .children(changed)
        });
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(lengths::S_1))
            .children(self.children)
            .children(self.description.map(|description| {
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(description))
            }))
            .children(error_text(self.errors));
        let side_by_side = match self.orientation {
            Orientation::Vertical => false,
            Orientation::Horizontal => true,
            Orientation::Responsive => !self.narrow,
        };
        let el = div().flex().text_scale(TextSize::Md);
        let el = if side_by_side {
            let el = el.gap(px(if self.orientation == Orientation::Horizontal {
                lengths::S_3
            } else {
                lengths::S_5
            }));
            if self.orientation == Orientation::Responsive {
                el.items_start().children(label.map(|label| {
                    slot_label(label.w(px(LABEL_COLUMN)).h(px(lengths::CONTROL_H_LG)))
                }))
            } else {
                el.items_center().children(label.map(slot_label))
            }
        } else {
            el.flex_col()
                .gap(px(lengths::S_2))
                .children(label.map(slot_label))
        };
        mark("field", el.child(body))
            .data("slot", "field")
            .data("orientation", self.orientation.name())
    }
}

fn slot_label(label: impl IntoElement) -> impl IntoElement {
    mark("field-label", label).data("slot", "field-label")
}
