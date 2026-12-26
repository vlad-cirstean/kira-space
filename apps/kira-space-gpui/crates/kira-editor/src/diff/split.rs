//! The draggable split of a side-by-side diff, with Monaco's bounds: each side keeps 100 px, a
//! double click goes back to halves.

use gpui::{
    Axis, Context, DragMoveEvent, EntityId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Styled as _, div, relative,
};
use gpui_component::diff::DiffFileStatus;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::mark::mark;
use kira_ui::panel::{GripKey, GripPaint, on_reset, resize_grip};
use kira_ui::scale::Space;

use super::DiffView;

const HALVES: f32 = 0.5;
const SIDE_MIN: f32 = 100.0;
const KEY_STEP: f32 = 10.0;

/// What a drag of the grip carries: its view, since every diff hears every such drag.
#[derive(Clone)]
pub(super) struct SplitDrag(EntityId);

pub(super) struct Split {
    /// The original side's share asked for, before the bounds of the width drawn.
    asked: f32,
    focus: FocusHandle,
}

impl Split {
    pub(super) fn new(cx: &mut Context<DiffView>) -> Self {
        Self {
            asked: HALVES,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// The share drawn at `width`, within what the library takes.
    pub(super) fn ratio(&self, width: Pixels) -> f32 {
        bounded(self.asked, f32::from(width))
    }
}

fn bounded(asked: f32, width: f32) -> f32 {
    if width <= SIDE_MIN * 2.0 {
        return HALVES;
    }
    let side = SIDE_MIN / width;
    asked.clamp(side, 1.0 - side).clamp(0.1, 0.9)
}

impl DiffView {
    /// The grip over the split, where two sides are drawn.
    pub(super) fn split_grip(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let file = self.state.as_ref()?.read(cx).files().first()?;
        // One column in either layout.
        let single = matches!(
            file.status(),
            DiffFileStatus::Unchanged | DiffFileStatus::Conflicted
        );
        if self.inline || single {
            return None;
        }
        let ratio = self.split.ratio(self.width.get());
        let view = cx.entity();
        let grip = resize_grip(
            (Axis::Horizontal, GripPaint::Whole),
            "diff-split",
            t(cx, common::DIFF_RESIZE_SPLIT_LABEL, &[]),
            &self.split.focus,
            SplitDrag(view.entity_id()),
            move |key, _, cx| view.update(cx, |this, cx| this.key_split(key, cx)),
        )
        // The wheel over the split line still scrolls the diff under it.
        .block_mouse_except_scroll();
        let me = cx.weak_entity();
        let grip = on_reset(grip, move |_, cx| {
            me.update(cx, |this, cx| this.ask_split(HALVES, cx)).ok();
        });
        let grip = mark("diff-sash", grip)
            .focus(&self.split.focus)
            .data("valuenow", (ratio * 100.0).round().to_string());
        // The grip sits on its parent's right edge, so the parent ends half a grip past the split.
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(ratio))
                .ml(-(Space::S3.px() / 2.0))
                .w(Space::S3.px())
                .child(grip),
        )
    }

    pub(super) fn drag_split(
        &mut self,
        event: &DragMoveEvent<SplitDrag>,
        _: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let width = f32::from(event.bounds.size.width);
        if event.drag(cx).0 != cx.entity_id() || width <= 0.0 {
            return;
        }
        let at = f32::from(event.event.position.x - event.bounds.left());
        self.ask_split(bounded(at / width, width), cx);
    }

    fn key_split(&mut self, key: GripKey, cx: &mut Context<Self>) {
        let width = f32::from(self.width.get());
        let now = bounded(self.split.asked, width);
        let step = KEY_STEP / width.max(1.0);
        let asked = match key {
            GripKey::Back => now - step,
            GripKey::On => now + step,
            GripKey::Home => 0.0,
            GripKey::End => 1.0,
        };
        self.ask_split(bounded(asked, width), cx);
    }

    fn ask_split(&mut self, asked: f32, cx: &mut Context<Self>) {
        if self.split.asked != asked {
            self.split.asked = asked;
            cx.notify();
        }
    }
}
