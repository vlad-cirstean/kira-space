//! The graph column's measures, in pixels.

pub const LANE_WIDTH: f32 = 13.0;
pub const PAD_LEFT: f32 = 11.0;
pub const GUTTER_PAD: f32 = 6.0;
pub const NODE_RADIUS: f32 = 3.4;
pub const MERGE_RADIUS: f32 = 4.2;
pub const HEAD_RING_RADIUS: f32 = 5.6;
pub const HEAD_RING_STROKE: f32 = 2.0;
pub const HEAD_HALO_RADIUS: f32 = 6.2;
pub const STROKE_WIDTH: f32 = 1.6;
pub const MAX_LANES: u32 = 12;
pub const OVERDRAW: f32 = 0.5;
pub const COLLAPSED_DOT_RADIUS: f32 = 1.8;
pub const COLLAPSED_DOT_GAP: f32 = 4.5;
pub const DEFAULT_LANE_CAP: u32 = 6;

/// The width that shows `lanes` lanes, up to the cap.
pub fn graph_column_width(lanes: u32) -> f32 {
    PAD_LEFT + lanes.min(MAX_LANES) as f32 * LANE_WIDTH + GUTTER_PAD
}
