//! The band over a view, a panel or a popover, as the web's `ViewToolbar`, `PanelHeader`,
//! `PanelBar` and `PopoverBar`.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::controls::Tone;
use crate::layout::{row, spacer};
use crate::mark::mark;
use crate::scale::{HAIRLINE, Height, Space};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::colours;

/// A one-line strip at the edge of a pane: a count, or how a run ended. `tone` colours its words.
pub fn status_line(tone: Tone) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_by(Space::S3)
        .pad_x(Space::S3)
        .pad_y(Space::S1)
        .bg(colours::BG_ELEVATED.hsla())
        .text_scale(TextSize::Sm)
        // Plain words are muted, a step above the muted tone's subtle ink.
        .text_color(match tone {
            Tone::Muted => colours::FG_MUTED.hsla(),
            tone => tone.colour().hsla(),
        })
}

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
    /// The buttons that close a popover, over a rule and at the far end.
    Footer,
    /// The last band of a window: what it acts on, then its buttons, over a rule.
    WindowFooter,
}

#[derive(IntoElement, Default)]
pub struct Toolbar {
    testid: Option<SharedString>,
    kind: ToolbarKind,
    band: Option<Hsla>,
    wrap: bool,
    landmark: bool,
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

    /// Controls that do not fit move to a further line, and the band grows with them.
    #[must_use]
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// A toolbar to assistive tools, the web's `role="toolbar"`; it needs a test id.
    #[must_use]
    pub fn landmark(mut self) -> Self {
        self.landmark = true;
        self
    }

    /// Adds a control at the far end.
    #[must_use]
    pub fn end(mut self, control: impl IntoElement) -> Self {
        self.end.push(control.into_any_element());
        self
    }

    fn wrapped(&self, band: Div) -> Div {
        match self.kind {
            ToolbarKind::Plain | ToolbarKind::Bordered => band
                .flex_wrap()
                .h_auto()
                .min_h(Height::Bar.px())
                .pad_y(Space::S2),
            ToolbarKind::Panel => band.flex_row().flex_wrap().items_center(),
            ToolbarKind::Header
            | ToolbarKind::Popover
            | ToolbarKind::Footer
            | ToolbarKind::WindowFooter => band.flex_wrap(),
        }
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
            ToolbarKind::Footer | ToolbarKind::WindowFooter => {
                let bar = line().border_t(px(HAIRLINE)).edge();
                if self.kind == ToolbarKind::Footer {
                    bar.justify_end()
                        .gap_by(Space::S2)
                        .pad_x(Space::S3)
                        .pad_y(Space::S2)
                } else {
                    bar.gap_by(Space::S4).pad_x(Space::S5).pad_y(Space::S4)
                }
            }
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
        let mut frame = self.frame();
        if self.wrap {
            frame = self.wrapped(frame);
        }
        let mut bar = frame
            .when_some(self.band, |el, fill| el.bg(fill))
            .children(self.start);
        if !self.end.is_empty() {
            let end = row(Space::S2).flex_none().children(self.end);
            bar = bar.child(spacer()).child(end);
        }
        match self.testid {
            Some(testid) if self.landmark => {
                let bar = bar.id(testid.clone()).role(Role::Toolbar);
                mark(testid, bar).into_any_element()
            }
            Some(testid) => mark(testid, bar).into_any_element(),
            None => bar.into_any_element(),
        }
    }
}
