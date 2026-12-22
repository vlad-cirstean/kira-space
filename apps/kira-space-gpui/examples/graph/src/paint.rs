//! One row's graph, the shapes of `packages/git-ui/src/graph/rowSvg.ts` with the constants of
//! `geometry.ts`.

use gpui::{
    BorderStyle, Bounds, PathBuilder, Pixels, Point, Rgba, Window, fill, point, px, quad, size,
    transparent_black,
};

use crate::data::{Edge, Kind, Row};

const LANE_WIDTH: f32 = 13.0;
const PAD_LEFT: f32 = 11.0;
const GUTTER_PAD: f32 = 6.0;
const NODE_RADIUS: f32 = 3.4;
const MERGE_RADIUS: f32 = 4.2;
const HEAD_RING_RADIUS: f32 = 5.6;
const HEAD_RING_STROKE: f32 = 2.0;
const HEAD_HALO_RADIUS: f32 = 6.2;
const STROKE: f32 = 1.6;
const MAX_LANES: u32 = 12;
const OVERDRAW: f32 = 0.5;
pub(crate) const PALETTE: usize = 8;

pub(crate) struct Colors {
    pub lanes: [Rgba; PALETTE],
    pub info: Rgba,
}

impl Colors {
    fn lane(&self, color: u32) -> Rgba {
        self.lanes[color as usize % PALETTE]
    }
}

pub(crate) fn column_width(lanes: u32) -> f32 {
    PAD_LEFT + lanes.min(MAX_LANES) as f32 * LANE_WIDTH + GUTTER_PAD
}

fn lane_x(lane: u32) -> f32 {
    PAD_LEFT + lane.min(MAX_LANES - 1) as f32 * LANE_WIDTH + LANE_WIDTH / 2.0
}

/// Adds one edge's part of this row to `path`; `origin` is the row's top left corner.
fn edge(path: &mut PathBuilder, e: &Edge, row: u32, origin: Point<Pixels>, height: f32) {
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    let center = height / 2.0;
    let (from, to, y0, y1) = if row == e.from_row {
        (e.from_lane, e.run_lane, center, height + OVERDRAW)
    } else if row == e.to_row {
        (e.run_lane, e.to_lane, -OVERDRAW, center)
    } else {
        (e.run_lane, e.run_lane, -OVERDRAW, height + OVERDRAW)
    };
    let (x0, x1) = (lane_x(from), lane_x(to));
    path.move_to(at(x0, y0));
    if x0 == x1 {
        path.line_to(at(x0, y1));
    } else {
        let mid = (y0 + y1) / 2.0;
        path.cubic_bezier_to(at(x1, y1), at(x0, mid), at(x1, mid));
    }
}

fn dot(window: &mut Window, center: Point<Pixels>, radius: f32, color: Rgba) {
    let bounds = Bounds::new(
        point(center.x - px(radius), center.y - px(radius)),
        size(px(radius * 2.0), px(radius * 2.0)),
    );
    window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
}

/// A stroke of `width` centred on the circle of `radius`, as SVG draws it.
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
    let mut path = PathBuilder::stroke(px(STROKE)).dash_array(&[px(STROKE), px(STROKE)]);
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
pub(crate) fn row(
    window: &mut Window,
    colors: &Colors,
    node: &Row,
    index: u32,
    edges: &[Edge],
    origin: Point<Pixels>,
    height: f32,
) {
    let center = point(
        origin.x + px(lane_x(node.lane)),
        origin.y + px(height / 2.0),
    );
    if node.head {
        let mut halo = colors.info;
        halo.a = 0.15;
        dot(window, center, HEAD_HALO_RADIUS, halo);
    }

    for (color, stroke) in colors.lanes.iter().enumerate() {
        let mut own = edges
            .iter()
            .filter(|e| e.color as usize % PALETTE == color)
            .peekable();
        if own.peek().is_none() {
            continue;
        }
        let mut path = PathBuilder::stroke(px(STROKE));
        for e in own {
            edge(&mut path, e, index, origin, height);
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, *stroke);
        }
    }

    let color = colors.lane(node.color);
    match node.kind {
        Kind::Stash => dashed_ring(window, center, color),
        Kind::Commit => dot(window, center, NODE_RADIUS, color),
        Kind::Merge => {
            dot(window, center, NODE_RADIUS, color);
            ring(window, center, MERGE_RADIUS, STROKE, color);
        }
    }
    if node.head {
        ring(
            window,
            center,
            HEAD_RING_RADIUS,
            HEAD_RING_STROKE,
            colors.info,
        );
    }
}
