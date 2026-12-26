use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, IntoElement, ParentElement as _, RenderOnce, Window};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::scale::Space;
use kira_ui::{column, row};

/// The web's `ApprovalPairs` cap.
const VISIBLE: usize = 3;

type Draw = Box<dyn FnOnce(usize) -> AnyElement>;

/// A list that keeps its rows past the third behind "+N more" until it is pressed. `draw` draws
/// that many rows.
#[derive(IntoElement)]
pub(super) struct Folded {
    id: &'static str,
    total: usize,
    draw: Draw,
}

pub(super) fn folded(
    id: &'static str,
    total: usize,
    draw: impl FnOnce(usize) -> AnyElement + 'static,
) -> Folded {
    Folded {
        id,
        total,
        draw: Box::new(draw),
    }
}

impl RenderOnce for Folded {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state(self.id, cx, |_, _| false);
        let hidden = if *open.read(cx) {
            0
        } else {
            self.total.saturating_sub(VISIBLE)
        };
        column(Space::S0)
            .child((self.draw)(self.total - hidden))
            .when(hidden > 0, |el| {
                let count = [("count", Arg::Count(hidden as i64))];
                let more = action_button("approval-more")
                    .label(t(cx, common::MORE_LABEL, &count))
                    .variant(ButtonVariant::LinkMeta)
                    .size(ButtonSize::Inline)
                    .on_press(move |_, cx| {
                        open.update(cx, |open, cx| {
                            *open = true;
                            cx.notify();
                        });
                    });
                // Its own row, so it stays as wide as its words.
                el.child(row(Space::S0).child(more))
            })
    }
}
