//! The title strip of a detail pane, as the web's `DetailHeader`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled as _, Window, div, relative,
};

use crate::icon::icon;
use crate::layout::{column, row, spacer};
use crate::mark::{mark, text};
use crate::scale::{Height, IconSize, Space};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::colours;

#[derive(IntoElement)]
pub struct DetailHeader {
    testid: SharedString,
    title: SharedString,
    title_testid: Option<SharedString>,
    icon: Option<SharedString>,
    leading: Vec<AnyElement>,
    control: Option<AnyElement>,
    eyebrow: Option<AnyElement>,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    description: Vec<AnyElement>,
    wrap: bool,
    data: bool,
    flush: bool,
    body: Vec<AnyElement>,
}

/// Children go under the title row.
pub fn detail_header(
    testid: impl Into<SharedString>,
    title: impl Into<SharedString>,
) -> DetailHeader {
    DetailHeader {
        testid: testid.into(),
        title: title.into(),
        title_testid: None,
        icon: None,
        leading: Vec::new(),
        control: None,
        eyebrow: None,
        meta: Vec::new(),
        actions: Vec::new(),
        description: Vec::new(),
        wrap: false,
        data: false,
        flush: false,
        body: Vec::new(),
    }
}

impl DetailHeader {
    #[must_use]
    pub fn title_testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.title_testid = Some(testid.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// Content in place of the icon.
    #[must_use]
    pub fn leading(mut self, item: impl IntoElement) -> Self {
        self.leading.push(item.into_any_element());
        self
    }

    /// Takes the title's place, as an inline edit does.
    #[must_use]
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// The line above the title row.
    #[must_use]
    pub fn eyebrow(mut self, item: impl IntoElement) -> Self {
        self.eyebrow = Some(item.into_any_element());
        self
    }

    #[must_use]
    pub fn meta(mut self, item: impl IntoElement) -> Self {
        self.meta.push(item.into_any_element());
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    #[must_use]
    pub fn description(mut self, item: impl IntoElement) -> Self {
        self.description.push(item.into_any_element());
        self
    }

    /// A long title wraps instead of being cut.
    #[must_use]
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// A title that came from data.
    #[must_use]
    pub fn data(mut self) -> Self {
        self.data = true;
        self
    }

    /// No padding of its own.
    #[must_use]
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl ParentElement for DetailHeader {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

/// A group of the title row, one large control high.
fn group(gap: Space) -> Div {
    row(gap).flex_none().tall(Height::ControlLg)
}

impl RenderOnce for DetailHeader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let title = mark(
            self.title_testid
                .unwrap_or_else(|| format!("{}-title", self.testid).into()),
            text(self.title),
        )
        .heading(2);
        let title = div()
            .flex_1()
            .min_w_0()
            .text_scale(TextSize::Lg)
            .font_weight(FontWeight::MEDIUM)
            .when(self.data, |el| el.font_data())
            .map(|el| {
                if self.wrap {
                    el.flex()
                        .items_center()
                        .min_h(Height::ControlLg.px())
                        .line_height(relative(1.375))
                } else {
                    el.truncated(Truncate::End)
                }
            })
            .child(title);
        let mut line = div()
            .flex()
            .min_w_0()
            .min_h(Height::ControlLg.px())
            .gap_by(Space::S4)
            .map(|el| {
                if self.wrap {
                    el.items_start()
                } else {
                    el.items_center()
                }
            });
        if !self.leading.is_empty() {
            line = line.child(group(Space::S3).children(self.leading));
        } else if let Some(name) = self.icon {
            line = line.child(
                group(Space::S3)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(icon(name).sized(IconSize::Md)),
            );
        }
        // A title takes the free width; a control keeps its own.
        let free = self.control.is_some();
        line = match self.control {
            Some(control) => line.child(control),
            None => line.child(title),
        };
        if !self.meta.is_empty() {
            line = line.child(
                group(Space::S3)
                    .min_w_0()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .children(self.meta),
            );
        }
        if !self.actions.is_empty() {
            line = line
                .when(free, |line| line.child(spacer()))
                .child(group(Space::S2).children(self.actions));
        }
        let mut header = column(Space::S1)
            .flex_none()
            .when(!self.flush, |el| el.pad_x(Space::S5).pad_y(Space::S4))
            .children(
                self.eyebrow
                    .map(|item| row(Space::S3).min_w_0().child(item)),
            )
            .child(line);
        if !self.description.is_empty() {
            header = header.child(
                column(Space::S1)
                    .min_w_0()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .children(self.description),
            );
        }
        if !self.body.is_empty() {
            header = header.child(column(Space::S3).pt(Space::S2.px()).children(self.body));
        }
        mark(self.testid, header).data("slot", "detail-header")
    }
}
