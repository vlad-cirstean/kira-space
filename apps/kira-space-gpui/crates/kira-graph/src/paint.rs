use gpui::{
    AnyElement, BorderStyle, Bounds, IntoElement, PathBuilder, Pixels, Point, Rgba, Styled as _,
    Window, canvas, div, fill, point, prelude::*, px, quad, size, transparent_black,
};
use kira_git_state::graph::geometry::{
    COLLAPSED_DOT_GAP, COLLAPSED_DOT_RADIUS, HEAD_HALO_RADIUS, HEAD_RING_RADIUS, HEAD_RING_STROKE,
    LANE_WIDTH, MAX_LANES, MERGE_RADIUS, NODE_RADIUS, OVERDRAW, PAD_LEFT, STROKE_WIDTH,
};
use kira_git_state::graph::{Edge, NodeKind, RowSlice};
use kira_ui::mark::mark;

type LaneColor = Rgba;

/// The colours a row is painted with.
#[derive(Clone, Copy)]
pub struct Colors {
    pub lanes: [Rgba; 8],
    /// The checked-out commit's ring and halo.
    pub info: Rgba,
}

impl Colors {
    fn lane(&self, color: u32) -> LaneColor {
        self.lanes[color as usize % self.lanes.len()]
    }
}

/// A lane past the last one is drawn on the last: the graph must not eat the panel.
fn lane_x(lane: u32) -> f32 {
    PAD_LEFT + lane.min(MAX_LANES - 1) as f32 * LANE_WIDTH + LANE_WIDTH / 2.0
}

/// One edge's part of display row `row`, as x and y offsets in it: a vertical run, or a bend
/// between two lanes. Open ends overdraw, so rows meet without a seam.
fn segment(edge: &Edge, row: u32, height: f32, node_y: f32) -> (f32, f32, f32, f32) {
    let (from, to, top, bottom) = if row == edge.from_row {
        (edge.from_lane, edge.run_lane, node_y, height + OVERDRAW)
    } else if row == edge.to_row {
        (edge.run_lane, edge.to_lane, -OVERDRAW, node_y)
    } else {
        (edge.run_lane, edge.run_lane, -OVERDRAW, height + OVERDRAW)
    };
    (lane_x(from), lane_x(to), top, bottom)
}

fn dot(window: &mut Window, center: Point<Pixels>, radius: f32, color: Rgba) {
    let bounds = Bounds::new(
        point(center.x - px(radius), center.y - px(radius)),
        size(px(radius * 2.0), px(radius * 2.0)),
    );
    window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
}

/// A stroke of `width` centred on the circle of `radius`.
fn ring(window: &mut Window, center: Point<Pixels>, radius: f32, width: f32, color: Rgba) {
    let outer = radius + width / 2.0;
    let bounds = Bounds::new(
        point(center.x - px(outer), center.y - px(outer)),
        size(px(outer * 2.0), px(outer * 2.0)),
    );
    window.paint_quad(quad(
        bounds,
        px(outer),
        transparent_black(),
        px(width),
        color,
        BorderStyle::Solid,
    ));
}

fn dashed_ring(window: &mut Window, center: Point<Pixels>, color: Rgba) {
    let mut path =
        PathBuilder::stroke(px(STROKE_WIDTH)).dash_array(&[px(STROKE_WIDTH), px(STROKE_WIDTH)]);
    let radii = point(px(NODE_RADIUS), px(NODE_RADIUS));
    let right = point(center.x + px(NODE_RADIUS), center.y);
    let left = point(center.x - px(NODE_RADIUS), center.y);
    path.move_to(right);
    path.arc_to(radii, px(0.0), false, true, left);
    path.arc_to(radii, px(0.0), false, true, right);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Halo, then edges (one path per colour), then the node.
fn paint(
    window: &mut Window,
    colors: &Colors,
    slice: &RowSlice,
    row: u32,
    origin: Point<Pixels>,
    height: f32,
    node_y: f32,
) {
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    let center = slice.lane.map(|lane| at(lane_x(lane), node_y));
    let head = slice.is_head && slice.node_kind != NodeKind::Collapsed;
    if let Some(center) = center.filter(|_| head) {
        let mut halo = colors.info;
        halo.a = 0.15;
        dot(window, center, HEAD_HALO_RADIUS, halo);
    }

    for (index, stroke) in colors.lanes.iter().enumerate() {
        let mut own = slice
            .segments
            .iter()
            .filter(|e| e.color as usize % colors.lanes.len() == index)
            .peekable();
        if own.peek().is_none() {
            continue;
        }
        let mut path = PathBuilder::stroke(px(STROKE_WIDTH));
        for edge in own {
            let (x0, x1, y0, y1) = segment(edge, row, height, node_y);
            path.move_to(at(x0, y0));
            if x0 == x1 {
                path.line_to(at(x0, y1));
            } else {
                let middle = (y0 + y1) / 2.0;
                path.cubic_bezier_to(at(x1, y1), at(x0, middle), at(x1, middle));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, *stroke);
        }
    }

    let Some(center) = center else {
        return;
    };
    let color = colors.lane(slice.color);
    match slice.node_kind {
        NodeKind::Collapsed => {
            for step in [-1.0, 0.0, 1.0] {
                let at = point(center.x, center.y + px(step * COLLAPSED_DOT_GAP));
                dot(window, at, COLLAPSED_DOT_RADIUS, color);
            }
        }
        NodeKind::Stash => dashed_ring(window, center, color),
        NodeKind::Commit => dot(window, center, NODE_RADIUS, color),
        NodeKind::Merge => {
            dot(window, center, NODE_RADIUS, color);
            ring(window, center, MERGE_RADIUS, STROKE_WIDTH, color);
        }
    }
    if head {
        ring(
            window,
            center,
            HEAD_RING_RADIUS,
            HEAD_RING_STROKE,
            colors.info,
        );
    }
}

/// Invisible boxes over what is painted: one per lane colour's edges, one for the node.
fn parts(slice: &RowSlice, lanes: usize, row: u32, height: f32, node_y: f32) -> Vec<AnyElement> {
    let area =
        |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h));
    let mut out = Vec::new();
    for index in 0..lanes {
        let ends = slice
            .segments
            .iter()
            .filter(|e| e.color as usize % lanes == index)
            .map(|edge| segment(edge, row, height, node_y));
        let bounds = ends.fold(
            None,
            |all: Option<(f32, f32, f32, f32)>, (x0, x1, y0, y1)| {
                let (left, right, top, bottom) = (x0.min(x1), x0.max(x1), y0, y1);
                Some(match all {
                    None => (left, right, top, bottom),
                    Some(b) => (b.0.min(left), b.1.max(right), b.2.min(top), b.3.max(bottom)),
                })
            },
        );
        let Some((left, right, top, bottom)) = bounds else {
            continue;
        };
        let edge = area(
            left - STROKE_WIDTH / 2.0,
            top,
            right - left + STROKE_WIDTH,
            bottom - top,
        );
        out.push(
            mark("graph-edge", edge)
                .data("dashed", "false")
                .into_any_element(),
        );
    }
    if let Some(lane) = slice.lane {
        let node = area(
            lane_x(lane) - NODE_RADIUS,
            node_y - NODE_RADIUS,
            NODE_RADIUS * 2.0,
            NODE_RADIUS * 2.0,
        );
        out.push(mark("graph-node", node).into_any_element());
    }
    out
}

/// The dashed node of the working tree in `lane`, over the strip above the graph.
pub fn working_node(colors: Colors, lane: u32, color: u32) -> impl IntoElement {
    let color = colors.lane(color);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = point(
                bounds.origin.x + px(lane_x(lane)),
                bounds.origin.y + bounds.size.height / 2.0,
            );
            dashed_ring(window, center, color);
        },
    )
    .size_full()
}

/// The graph cell of display row `row`, `width` by `height`. `node_y` is the node's centre: a row
/// with a badge line is taller than its commit line.
pub fn graph_cell(
    slice: RowSlice,
    row: u32,
    width: f32,
    height: f32,
    node_y: f32,
    colors: Colors,
) -> impl IntoElement {
    let lane = slice.lane.map(|l| l.to_string()).unwrap_or_default();
    let kind = match slice.node_kind {
        NodeKind::Commit => "commit",
        NodeKind::Merge => "merge",
        NodeKind::Stash => "stash",
        NodeKind::Collapsed => "collapsed",
    };
    let parts = parts(&slice, colors.lanes.len(), row, height, node_y);
    let painted = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            paint(window, &colors, &slice, row, bounds.origin, height, node_y);
        },
    )
    .size_full();
    let cell = div()
        .relative()
        .w(px(width))
        .h(px(height))
        .child(painted)
        .children(parts);
    mark("graph-svg", cell)
        .data("lane", lane)
        .data("kind", kind)
}
