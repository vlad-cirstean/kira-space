//! The window's top-right column: chips first, toasts below them. Each block has its own view,
//! so a block is placed by the heights the blocks above it reported.

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, InteractiveElement as _, ParentElement as _,
    Pixels, Styled as _, Window, div, px,
};
use kira_ui::overlay::{Order, raised};
use kira_ui::tokens::lengths;

use super::overlays::OverlayRegistry;

/// The blocks, top to bottom.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CornerSlot {
    Prompts,
    Toasts,
}

const BLOCKS: usize = 2;

#[derive(Default)]
pub struct Corner {
    heights: [Pixels; BLOCKS],
}

impl Corner {
    /// The column of `window`; a window with no overlays gets one of its own.
    pub fn of(window: &Window, cx: &mut App) -> Entity<Self> {
        OverlayRegistry::of(window.window_handle().window_id(), cx)
            .map(|overlays| overlays.corner)
            .unwrap_or_else(|| cx.new(|_| Self::default()))
    }

    /// Where `slot` starts: under the title bar and every block above that shows something.
    fn top(&self, slot: CornerSlot) -> Pixels {
        let gap = px(lengths::S_4);
        self.heights[..slot as usize]
            .iter()
            .filter(|height| **height > px(0.0))
            .fold(px(lengths::TITLEBAR_H) + gap, |top, height| {
                top + *height + gap
            })
    }

    /// The column of one block, over dialogs. Draw it even when it holds nothing, so its room is given back.
    pub fn block(
        corner: &Entity<Self>,
        slot: CornerSlot,
        children: impl IntoIterator<Item = AnyElement>,
        cx: &App,
    ) -> Div {
        let measured = corner.clone();
        // A press on a notice is not one on what lies under it, a dialog's scrim included.
        let children = children
            .into_iter()
            .map(|child| div().occlude().child(child));
        let column = div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(lengths::S_4))
            .children(children)
            .on_children_prepainted(move |bounds, window, cx| {
                let top = bounds.iter().map(|b| b.top()).reduce(Pixels::min);
                let bottom = bounds.iter().map(|b| b.bottom()).reduce(Pixels::max);
                let height = top
                    .zip(bottom)
                    .map_or(px(0.0), |(top, bottom)| bottom - top);
                if measured.read(cx).heights[slot as usize] == height {
                    return;
                }
                let measured = measured.clone();
                // After the draw: a notify during it is dropped.
                window.defer(cx, move |_, cx| {
                    measured.update(cx, |corner, cx| {
                        corner.heights[slot as usize] = height;
                        cx.notify();
                    });
                });
            });
        div()
            .absolute()
            .top(corner.read(cx).top(slot))
            .right(px(lengths::S_6))
            .child(raised(Order::Notice, column))
    }
}
