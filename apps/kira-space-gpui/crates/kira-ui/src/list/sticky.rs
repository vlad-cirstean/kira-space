//! The band of pinned ancestors at the top of a tree list: which rows stick and where. The geometry
//! of the web's `stickyBand.ts`.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    Point, Styled as _, UniformListDecoration, Window, div,
};

use super::virtual_list::ListRow;
use crate::mark::mark;

/// Connection, database, schema: deeper ancestors waste a narrow panel.
pub const STICKY_MAX_ROWS: usize = 3;

/// One pinned row: its index in the flat list and its top, px from the viewport's. Negative while
/// the next section pushes it out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    index: usize,
    top: f32,
}

/// Ancestors of `anchor`, outermost first: the nearest preceding row at each shallower depth.
fn ancestors(rows: &[ListRow], anchor: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut want = rows[anchor].depth;
    for at in (0..anchor).rev() {
        if want == 0 {
            break;
        }
        if rows[at].depth + 1 == want {
            out.push(at);
            want -= 1;
        }
    }
    out.reverse();
    out
}

pub(crate) fn band(rows: &[ListRow], scroll_top: f32, height: f32, max: usize) -> Vec<Slot> {
    if rows.is_empty() || height <= 0.0 || max == 0 {
        return Vec::new();
    }
    let anchor = ((scroll_top / height).floor().max(0.0) as usize).min(rows.len() - 1);
    let mut chain = ancestors(rows, anchor);
    // The anchor joins the chain only as an expanded parent.
    if rows[anchor].has_children && rows[anchor].expanded {
        chain.push(anchor);
    }
    chain.truncate(max);
    // Where each candidate's subtree ends, in viewport px.
    let ends: Vec<f32> = chain
        .iter()
        .map(|&at| {
            let depth = rows[at].depth;
            (at + 1..rows.len())
                .find(|&next| rows[next].depth <= depth)
                .map_or(f32::INFINITY, |next| next as f32 * height - scroll_top)
        })
        .collect();
    let top = |k: usize, kept: usize| (k as f32 * height).min(ends[k] - (kept - k) as f32 * height);
    // Kept candidates form a prefix: once one has not passed its slot, no deeper one has.
    (0..=chain.len())
        .rev()
        .find(|&kept| (0..kept).all(|k| (chain[k] as f32 * height - scroll_top) < top(k, kept)))
        .map_or_else(Vec::new, |kept| {
            (0..kept)
                .map(|k| Slot {
                    index: chain[k],
                    top: top(k, kept),
                })
                .collect()
        })
}

pub(super) type RenderPinned = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// The band as a decoration of the list, so it follows the offset of the same frame.
pub(super) struct Band {
    pub(super) rows: Rc<Vec<ListRow>>,
    pub(super) max: usize,
    pub(super) render: RenderPinned,
}

impl UniformListDecoration for Band {
    fn compute(
        &self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        scroll: Point<Pixels>,
        height: Pixels,
        _: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let slots = band(
            &self.rows,
            -f32::from(scroll.y),
            f32::from(height),
            self.max,
        );
        // The decoration's origin scrolls with the content, so the offset is taken back off. A row
        // pushed out is cut where the row above it ends, so they paint outermost first, the order
        // a spec reads them in.
        let row = f32::from(height);
        let mut above = f32::NEG_INFINITY;
        if slots.is_empty() {
            return div().into_any_element();
        }
        let tall = slots.iter().map(|s| s.top + row).fold(0.0, f32::max);
        let pinned = slots.into_iter().map(|slot| {
            let top = slot.top.max(above);
            let cut = (top - slot.top).min(row);
            above = slot.top + row;
            div()
                .absolute()
                .left_0()
                .w_full()
                .h(gpui::px(row - cut))
                .top(gpui::px(top))
                .overflow_hidden()
                .occlude()
                .child(
                    div()
                        .relative()
                        .top(gpui::px(-cut))
                        .h(height)
                        .child((self.render)(slot.index, window, cx)),
                )
        });
        let band = div()
            .absolute()
            .left_0()
            .w_full()
            .top(-scroll.y)
            .h(gpui::px(tall.max(0.0)))
            .children(pinned);
        div()
            .relative()
            .size_full()
            .child(mark("tree-sticky-band", band))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(depth: usize, parent: bool) -> ListRow {
        let mut row = ListRow::new("k", "row");
        row.depth = depth;
        row.has_children = parent;
        row.expanded = parent;
        row
    }

    #[test]
    fn pins_ancestors_and_pushes_them_out() {
        // a { b { c d } } e
        let rows = [
            row(0, true),
            row(1, true),
            row(2, false),
            row(2, false),
            row(0, false),
        ];
        let slots = |top: f32| {
            band(&rows, top, 10.0, STICKY_MAX_ROWS)
                .into_iter()
                .map(|s| (s.index, s.top))
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(0.0), []);
        assert_eq!(slots(5.0), [(0, 0.0)]);
        assert_eq!(slots(15.0), [(0, 0.0), (1, 10.0)]);
        // The subtree of `a` and `b` ends at row 4: both slide up with it.
        assert_eq!(slots(25.0), [(0, -5.0), (1, 5.0)]);
        assert_eq!(slots(40.0), []);
        assert_eq!(band(&rows, 5.0, 10.0, 1).len(), 1);
    }
}
