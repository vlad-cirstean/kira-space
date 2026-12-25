//! The band over a view, a panel or a popover, as the web's `ViewToolbar`, `PanelHeader`,
//! `PanelBar` and `PopoverBar`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled as _,
    Window, div,
};

use crate::layout::{row, spacer};
use crate::mark::mark;
use crate::scale::{Height, Space};
use crate::style::KiraStyle as _;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToolbarKind {
    /// The controls of a view: one bar high.
    #[default]
    Plain,
    /// A plain band over a rule.
    Bordered,
    /// The head of a side panel, drawn tighter.
    Header,
    /// Rows under a panel head: search, view tabs, filters.
    Panel,
    /// The controls at the top of a popover.
    Popover,
}

#[derive(IntoElement, Default)]
pub struct Toolbar {
    testid: Option<SharedString>,
    kind: ToolbarKind,
    band: Option<Hsla>,
    start: Vec<AnyElement>,
    end: Vec<AnyElement>,
}

/// A band of controls; its children sit at the start.
pub fn toolbar() -> Toolbar {
    Toolbar::default()
}

impl Toolbar {
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    #[must_use]
    pub fn kind(mut self, kind: ToolbarKind) -> Self {
        self.kind = kind;
        self
    }

    /// The fill of a band under its owner's colour.
    #[must_use]
    pub fn band(mut self, fill: impl Into<Option<Hsla>>) -> Self {
        self.band = fill.into();
        self
    }

    /// Adds a control at the far end.
    #[must_use]
    pub fn end(mut self, control: impl IntoElement) -> Self {
        self.end.push(control.into_any_element());
        self
    }

    fn frame(&self) -> Div {
        let line = || div().flex().flex_none().items_center();
        match self.kind {
            ToolbarKind::Plain => line().gap_by(Space::S3).pad_x(Space::S4).tall(Height::Bar),
            ToolbarKind::Bordered => line()
                .gap_by(Space::S3)
                .pad_x(Space::S4)
                .tall(Height::Bar)
                .rule_bottom()
                .edge(),
            ToolbarKind::Header => line().gap_by(Space::S2).pad_x(Space::S3).tall(Height::Bar),
            ToolbarKind::Panel => div()
                .flex()
                .flex_col()
                .flex_none()
                .gap_by(Space::S2)
                .pad_x(Space::S3)
                .pad_y(Space::S2),
            ToolbarKind::Popover => line().gap_by(Space::S2).pad(Space::S2),
        }
    }
}

impl ParentElement for Toolbar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.start.extend(elements);
    }
}

impl RenderOnce for Toolbar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut bar = self
            .frame()
            .when_some(self.band, |el, fill| el.bg(fill))
            .children(self.start);
        if !self.end.is_empty() {
            let end = row(Space::S2).flex_none().children(self.end);
            bar = bar.child(spacer()).child(end);
        }
        match self.testid {
            Some(testid) => mark(testid, bar).into_any_element(),
            None => bar.into_any_element(),
        }
    }
}
