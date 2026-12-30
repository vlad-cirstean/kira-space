//! The labelled field: label, control, description and errors.

use std::rc::Rc;

use crate::overlay::DelayedTooltip as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, div, px, relative,
};

use super::input::error_text;
use crate::controls::{Tone, focus_for, fold_head, status_dot, text_with_data};
use crate::icon::icon;
use crate::layout::{row, spacer};
use crate::mark::{caps, mark, text};
use crate::overlay::{tooltip_card, tooltip_of};
use crate::scale::{Height, IconSize, Space};
use crate::setters::{Fit, fit_method, fitted};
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

type OnToggle = Rc<dyn Fn(&mut Window, &mut App)>;

/// The heading of a section of rows: small capitals on a row of its own. It takes styles and
/// trailing children as a `div` does.
#[derive(IntoElement)]
pub struct SectionHeading {
    base: Div,
    label: SharedString,
    count: Option<usize>,
    /// The test id and state of a heading that folds its rows.
    fold: Option<(SharedString, bool, OnToggle)>,
    actions: Vec<AnyElement>,
    data: bool,
    children: Vec<AnyElement>,
}

pub fn section_heading(label: impl Into<SharedString>) -> SectionHeading {
    SectionHeading {
        base: div()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_SUBTLE.hsla())
            .flex()
            .items_center()
            .tall(Height::ControlSm)
            .pad_x(Space::S3),
        label: label.into(),
        count: None,
        fold: None,
        actions: Vec::new(),
        data: false,
        children: Vec::new(),
    }
}

impl SectionHeading {
    /// The number of rows, at the far end.
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A press folds the section; a chevron shows which way.
    #[must_use]
    pub fn collapsible(
        mut self,
        testid: impl Into<SharedString>,
        expanded: bool,
        on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.fold = Some((testid.into(), expanded, Rc::new(on_toggle)));
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// No side padding, where the section is already inset.
    #[must_use]
    pub fn flush(mut self) -> Self {
        self.base = self.base.px_0();
        self
    }

    /// Actions that do not fit beside the label drop to a line of their own.
    #[must_use]
    pub fn wrapping(mut self) -> Self {
        self.base = self.base.flex_wrap().h_auto().min_h(Height::ControlSm.px());
        self
    }

    /// On the chrome fill, the head of one group of a long list.
    #[must_use]
    pub fn banded(mut self) -> Self {
        self.base = self.base.bg(colours::BG_CHROME.hsla());
        self
    }

    /// A label that came from data: its own case, in the data font.
    #[must_use]
    pub fn data(mut self) -> Self {
        self.data = true;
        self
    }
}

impl Styled for SectionHeading {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl gpui::ParentElement for SectionHeading {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SectionHeading {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let label = if self.data {
            div()
                .min_w_0()
                .font_data()
                .child(text(self.label))
                .into_any_element()
        } else {
            caps(self.label).into_any_element()
        };
        let mut base = self.base;
        base = match &self.fold {
            Some((_, expanded, _)) => {
                let glyph = if *expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                };
                let chevron = icon(glyph).sized(IconSize::Xs);
                base.child(row(Space::S2).min_w_0().child(chevron).child(label))
            }
            None => base.child(label),
        };
        if let Some(count) = self.count {
            // Beside actions the count stays with its label; alone it takes the far end.
            let count = div().child(text(count.to_string()));
            base = if self.actions.is_empty() {
                base.child(spacer()).child(count)
            } else {
                base.child(count.pl(Space::S3.px()))
            };
        }
        if !self.actions.is_empty() {
            base = base
                .child(spacer())
                .child(row(Space::S2).flex_none().children(self.actions));
        }
        let base = base.children(self.children);
        let Some((testid, expanded, on_toggle)) = self.fold else {
            return base.into_any_element();
        };
        let focus = focus_for(&testid, window, cx);
        let pressed = fold_head(testid.clone(), &focus, expanded, Some(on_toggle)).child(base);
        mark(testid, pressed).focus(&focus).into_any_element()
    }
}

/// The legend over a set of fields.
pub fn field_legend(label: impl Into<SharedString>) -> gpui::Div {
    heading_text(label.into()).pt(px(lengths::S_2))
}

use crate::scale::LABEL_COLUMN;

#[derive(IntoElement)]
pub struct Field {
    label: Option<SharedString>,
    data_label: bool,
    required: bool,
    description: Option<SharedString>,
    description_data: Option<SharedString>,
    description_of: Option<AnyElement>,
    errors: Vec<SharedString>,
    errors_testid: Option<SharedString>,
    orientation: Orientation,
    narrow: bool,
    label_column: Option<f32>,
    label_top: bool,
    changed: Option<SharedString>,
    key: Option<SharedString>,
    action: Option<AnyElement>,
    children: Vec<AnyElement>,
    fit: Option<Fit>,
}

pub fn field(label: impl Into<SharedString>) -> Field {
    Field {
        label: Some(label.into()),
        data_label: false,
        required: false,
        description: None,
        description_data: None,
        description_of: None,
        errors: Vec::new(),
        errors_testid: None,
        orientation: Orientation::Vertical,
        narrow: false,
        label_column: None,
        label_top: false,
        changed: None,
        key: None,
        action: None,
        children: Vec::new(),
        fit: None,
    }
}

impl Field {
    fit_method!();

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

    /// The label beside the control in a column this wide, for rows that line up as a grid.
    #[must_use]
    pub fn label_column(mut self, width: f32) -> Self {
        self.label_column = Some(width);
        self
    }

    /// With [`Self::label_column`], the label on the first line's height, for a value of several
    /// lines.
    #[must_use]
    pub fn label_top(mut self) -> Self {
        self.label_top = true;
        self
    }

    /// A label that came from data, such as a parameter's name: in the data font.
    #[must_use]
    pub fn data_label(mut self) -> Self {
        self.data_label = true;
        self
    }

    /// A control at the far end of the label's row, such as a settings row's reset button.
    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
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

    /// Draws the description's `word` in the data font, as the web's `<code>` in it is.
    #[must_use]
    pub fn description_data(mut self, word: impl Into<SharedString>) -> Self {
        self.description_data = Some(word.into());
        self
    }

    /// [`Self::description`]'s look around an element that draws its own words, such as a sentence
    /// with chips in it.
    #[must_use]
    pub fn description_of(mut self, description: impl IntoElement) -> Self {
        self.description_of = Some(description.into_any_element());
        self
    }

    #[must_use]
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.errors.push(error.into());
        self
    }

    /// An error whose block specs find by `testid`.
    #[must_use]
    pub fn error_at(
        mut self,
        testid: impl Into<SharedString>,
        error: impl Into<SharedString>,
    ) -> Self {
        self.errors_testid = Some(testid.into());
        self.error(error)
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
                .delayed_tooltip(tooltip_of(tooltip_card(name)))
        });
        let data = self.data_label;
        let label = self.label.map(|label| {
            div()
                .when(data, |el| el.font_data())
                .flex()
                .items_center()
                .gap(px(lengths::S_1))
                .text_color(colours::FG_MUTED.hsla())
                .medium()
                // The web's label has no leading.
                .line_height(relative(1.0))
                .child(text(label))
                .children(
                    self.required
                        .then(|| div().text_color(colours::ERROR.hsla()).child(text("*"))),
                )
                .children(changed)
        });
        let action = self.action;
        let label = label.map(|label| match action {
            Some(action) => div()
                .flex()
                .items_center()
                .justify_between()
                .child(label)
                .child(action),
            None => label,
        });
        let errors_testid = self.errors_testid;
        let errors = error_text(self.errors).map(|errors| match errors_testid {
            Some(testid) => mark(testid, div().child(errors)).into_any_element(),
            None => errors.into_any_element(),
        });
        let words = self.description.map(|description| {
            let words = match &self.description_data {
                Some(word) => text_with_data(description, word),
                None => text(description),
            };
            words.into_any_element()
        });
        let description = words.or(self.description_of).map(|words| {
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .child(words)
        });
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(lengths::S_2))
            .children(self.children)
            .children(description)
            .children(errors);
        let column = self.label_column;
        let side_by_side = column.is_some()
            || match self.orientation {
                Orientation::Vertical => false,
                Orientation::Horizontal => true,
                Orientation::Responsive => !self.narrow,
            };
        let el = div().flex().text_scale(TextSize::Md);
        let top = self.label_top;
        let el = if let Some(width) = column {
            el.map(|el| {
                if top {
                    el.items_start()
                } else {
                    el.items_center()
                }
            })
            .gap(px(lengths::S_3))
            .children(label.map(|label| {
                let label = label
                    .w(px(width))
                    .flex_none()
                    .overflow_hidden()
                    .when(top, |el| el.h(Height::Control.px()));
                slot_label(label, data)
            }))
        } else if side_by_side {
            let el = el.gap(px(if self.orientation == Orientation::Horizontal {
                lengths::S_3
            } else {
                lengths::S_5
            }));
            if self.orientation == Orientation::Responsive {
                el.items_start().children(label.map(|label| {
                    slot_label(label.w(px(LABEL_COLUMN)).h(px(lengths::CONTROL_H_LG)), data)
                }))
            } else {
                el.items_center()
                    .children(label.map(|label| slot_label(label, data)))
            }
        } else {
            el.flex_col()
                .gap(px(lengths::S_2))
                .children(label.map(|label| slot_label(label, data)))
        };
        let marked = mark("field", el.child(body))
            .data("slot", "field")
            .data("orientation", self.orientation.name());
        fitted(self.fit, marked.into_any_element())
    }
}

fn slot_label(label: impl IntoElement, data_font: bool) -> impl IntoElement {
    let slot = mark("field-label", label).data("slot", "field-label");
    if data_font { slot.font_data() } else { slot }
}
