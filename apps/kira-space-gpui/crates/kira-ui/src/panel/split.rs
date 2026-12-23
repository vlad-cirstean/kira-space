//! Split panes over gpui-component's resizable group, which clamps each pane to its range and
//! shares a container resize. Only the mark and the plain-data panes are added.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Axis, ElementId, IntoElement, ParentElement as _, Pixels, RenderOnce,
    SharedString, Styled as _, Window, px,
};
use gpui_component::resizable::{h_resizable, resizable_panel, v_resizable};

use crate::mark::mark;
use crate::tokens::colours;

/// One pane: initial size and the range a drag may take it to, along the split axis.
pub struct SplitPane {
    pub content: AnyElement,
    pub size: Option<f32>,
    pub min: f32,
    pub max: Option<f32>,
    /// Keeps its size when the container resizes.
    pub fixed: bool,
}

impl SplitPane {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
            size: None,
            min: 80.0,
            max: None,
            fixed: false,
        }
    }

    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    #[must_use]
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = Some(max);
        self
    }

    /// The smallest size, with no upper bound.
    #[must_use]
    pub fn min_size(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    #[must_use]
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }
}

#[derive(IntoElement)]
pub struct SplitPanes {
    testid: SharedString,
    axis: Axis,
    panes: Vec<SplitPane>,
}

/// Panes side by side (`Axis::Horizontal`) or stacked (`Axis::Vertical`). The test id carries
/// `data-pane` with the axis name.
pub fn split_panes(
    testid: impl Into<SharedString>,
    axis: Axis,
    panes: Vec<SplitPane>,
) -> SplitPanes {
    SplitPanes {
        testid: testid.into(),
        axis,
        panes,
    }
}

impl RenderOnce for SplitPanes {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = ElementId::Name(format!("{}-group", self.testid).into());
        let mut group = match self.axis {
            Axis::Horizontal => h_resizable(id),
            Axis::Vertical => v_resizable(id),
        };
        // Like the web divider, a 1px hairline takes layout space at the end of each pane but the
        // last; the handle sits on the pane's far edge.
        let last = self.panes.len().saturating_sub(1);
        for (index, pane) in self.panes.into_iter().enumerate() {
            let line = if index < last { 1.0 } else { 0.0 };
            let max = pane.max.map_or(Pixels::MAX, |max| px(max + line));
            let mut panel = resizable_panel().size_range(px(pane.min + line)..max);
            if let Some(size) = pane.size {
                panel = panel.size(px(size + line));
            }
            if pane.fixed {
                panel = panel.fixed();
            }
            let content = gpui::div()
                .size_full()
                .overflow_hidden()
                .border_color(colours::BORDER.hsla())
                .when(index < last, |el| match self.axis {
                    Axis::Horizontal => el.border_r_1(),
                    Axis::Vertical => el.border_b_1(),
                })
                .child(pane.content);
            // A mark per pane, as the web twin's pane box, so a spec reads where it starts.
            group =
                group.child(panel.child(mark(format!("{}-pane-{index}", self.testid), content)));
        }
        let name = if self.axis == Axis::Horizontal {
            "horizontal"
        } else {
            "vertical"
        };
        mark(self.testid, group).pane(name)
    }
}
