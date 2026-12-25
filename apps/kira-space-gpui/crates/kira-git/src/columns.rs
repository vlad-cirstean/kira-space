//! The column header marks and the three drag handles on the column boundaries.

use gpui::{
    AnyElement, App, AppContext as _, Context, DragMoveEvent, Empty, FocusHandle,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::git;
use kira_ui::mark::mark;
use kira_ui::scale::{
    GRAPH_KEY_STEP, GRAPH_MAX_COLUMN, GRAPH_MIN_COLUMN, GRAPH_MIN_MESSAGE, Space,
};
use kira_ui::tokens::colours;

use crate::list::{Fit, graph_width};
use crate::view::RepoGraphView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Graph,
    Author,
    Date,
}

impl Column {
    const ALL: [Self; 3] = [Self::Graph, Self::Author, Self::Date];

    fn index(self) -> usize {
        match self {
            Self::Graph => 0,
            Self::Author => 1,
            Self::Date => 2,
        }
    }

    /// Where the handle sits: the column's edge toward the message.
    fn boundary(self, fit: Fit) -> f32 {
        match self {
            Self::Graph => fit.graph,
            Self::Author => fit.graph + fit.message,
            Self::Date => fit.graph + fit.message + fit.author,
        }
    }

    /// The width that puts the boundary at `x`.
    fn width_at(self, x: f32, fit: Fit, available: f32) -> f32 {
        match self {
            Self::Graph => x,
            Self::Author => available - fit.date - x,
            Self::Date => available - x,
        }
    }

    fn drawn(self, fit: Fit) -> f32 {
        match self {
            Self::Graph => fit.graph,
            Self::Author => fit.author,
            Self::Date => fit.date,
        }
    }
}

/// The hidden header: one mark per column, as the grid has no visible one.
pub(crate) fn header(compact: bool) -> AnyElement {
    let drawn = if compact { 2 } else { 4 };
    let columns = ["graph", "message", "author", "date"]
        .into_iter()
        .take(drawn)
        .map(|id| mark("grid-header-column", div().size_0()).data("id", id));
    div()
        .absolute()
        .size_0()
        .children(columns)
        .into_any_element()
}

impl RepoGraphView {
    /// Sets a column's width within what the other columns and the message leave.
    /// The widths `column` can take beside the others.
    fn column_range(&self, column: Column, cx: &App) -> (f32, f32) {
        let fit = self.fit;
        let lanes = self.session.read(cx).graph.read(cx).layout().lane_count();
        let floor = match column {
            Column::Graph => graph_width(0.0, lanes, true),
            Column::Author | Column::Date => GRAPH_MIN_COLUMN,
        };
        let others = fit.graph + fit.author + fit.date - column.drawn(fit);
        let limit =
            (self.width - GRAPH_MIN_MESSAGE - others).clamp(floor, GRAPH_MAX_COLUMN.max(floor));
        (floor, limit)
    }

    fn set_column(&mut self, column: Column, width: f32, cx: &mut Context<Self>) {
        let (floor, limit) = self.column_range(column, cx);
        let next = width.round().clamp(floor, limit);
        let widths = &mut self.view.column_widths;
        let stored = match column {
            Column::Graph => &mut widths.graph,
            Column::Author => &mut widths.author,
            Column::Date => &mut widths.date,
        };
        if column == Column::Graph {
            self.graph_auto = false;
        }
        if *stored != next {
            *stored = next;
            self.persist(cx);
            cx.notify();
        }
    }

    pub(crate) fn column_dragged(&mut self, event: &DragMoveEvent<Column>, cx: &mut Context<Self>) {
        let column = *event.drag(cx);
        let x = f32::from(event.event.position.x - event.bounds.origin.x);
        let width = column.width_at(x, self.fit, self.width);
        self.set_column(column, width, cx);
    }

    pub(crate) fn resize_handles(
        &self,
        focus: &[FocusHandle; 3],
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        Column::ALL
            .into_iter()
            .filter(|&column| column == Column::Graph || !self.view.detail_open)
            .map(|column| self.resize_handle(column, &focus[column.index()], cx))
            .collect()
    }

    fn resize_handle(&self, column: Column, focus: &FocusHandle, cx: &Context<Self>) -> AnyElement {
        let app: &App = cx;
        let label = match column {
            Column::Graph => git::GRID_RESIZE_GRAPH_LABEL,
            Column::Author => git::GRID_RESIZE_AUTHOR_LABEL,
            Column::Date => git::GRID_RESIZE_DATE_LABEL,
        };
        // Dragging left widens a column that sits right of the message.
        let sign = if column == Column::Graph { 1.0 } else { -1.0 };
        let drawn = column.drawn(self.fit);
        // Pointer target; the line drawn inside it is 2px.
        let hit = Space::S4.px();
        let handle = div()
            .id(("column-resize", column.index()))
            .role(gpui::Role::Splitter)
            .aria_label(t(app, label, &[]))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(column.boundary(self.fit)) - hit / 2.0)
            .w(hit)
            .flex()
            .justify_center()
            .cursor_col_resize()
            .track_focus(focus)
            .on_drag(column, |_, _, _, cx| cx.new(|_| Empty))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let step = match event.keystroke.key.as_str() {
                    "right" => sign * GRAPH_KEY_STEP,
                    "left" => -sign * GRAPH_KEY_STEP,
                    // Past the floor, which `set_column` holds it to.
                    "home" => -drawn,
                    _ => return,
                };
                cx.stop_propagation();
                this.set_column(column, drawn + step, cx);
            }))
            .child(
                div()
                    .w(Space::S1.px())
                    .h_full()
                    .group_hover("column-resize", |s| s.bg(colours::BORDER.hsla())),
            )
            .group("column-resize");
        let (floor, limit) = self.column_range(column, app);
        mark("grid-resize-handle", handle)
            .data("valuenow", drawn.round().to_string())
            .data("valuemin", floor.round().to_string())
            .data("valuemax", limit.round().to_string())
            .focus(focus)
            .into_any_element()
    }
}
