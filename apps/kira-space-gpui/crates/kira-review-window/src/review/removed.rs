//! The reviewed lines that left the branch, under the file lists.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_git_state::review_removed::ReviewRemoved;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, action_button, alert, badge,
    disclosure,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitsession::ReviewRemovedEntry;

pub(crate) struct Removed {
    state: Entity<ReviewRemoved>,
    open: bool,
    /// One clock per entry, by id.
    ages: Vec<(String, Entity<RelativeTime>)>,
    _observed: Subscription,
}

impl Removed {
    pub(crate) fn new(state: Entity<ReviewRemoved>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(&state, |this: &mut Self, _, cx| {
            this.ages(cx);
            cx.notify();
        });
        Self {
            state,
            open: true,
            ages: Vec::new(),
            _observed: observed,
        }
    }

    pub(crate) fn state(&self) -> Entity<ReviewRemoved> {
        self.state.clone()
    }

    fn ages(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<(String, i64)> = self
            .state
            .read(cx)
            .entries()
            .iter()
            .map(|e| (e.id.clone(), e.reviewed_at))
            .collect();
        self.ages = wanted
            .into_iter()
            .map(|(id, at)| {
                let clock = self
                    .ages
                    .iter()
                    .find(|(known, _)| *known == id)
                    .map_or_else(
                        || cx.new(|cx| RelativeTime::new(at, cx)),
                        |(_, clock)| clock.clone(),
                    );
                (id, clock)
            })
            .collect();
    }

    fn entry(&self, entry: &ReviewRemovedEntry, cx: &mut Context<Self>) -> AnyElement {
        let id = entry.id.clone();
        let state = self.state.clone();
        let dismiss = action_button("ade-review-removed-dismiss")
            .focus_key(format!("ade-review-removed-dismiss-{id}"))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::IconSm)
            .icon("close")
            .name(t(
                cx,
                space::ADE_REVIEW_REMOVED_DISMISS_ARIA,
                &[("path", Arg::Text(entry.path.clone()))],
            ))
            .tooltip(tooltip_card(t(
                cx,
                space::ADE_REVIEW_REMOVED_DISMISS_TOOLTIP,
                &[],
            )))
            .pending(self.state.read(cx).dismissing(&entry.id))
            .on_press({
                let id = id.clone();
                move |_, cx| state.update(cx, |state, cx| state.dismiss(id.clone(), cx))
            });
        let head = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(mark(
                "ade-review-removed-path",
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(entry.path.clone())),
            ))
            .when(entry.origin == "working", |el| {
                el.child(
                    badge("ade-review-removed-origin")
                        .variant(BadgeVariant::Info)
                        .label(t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[])),
                )
            })
            .child(dismiss);
        let age = self
            .ages
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, clock)| clock.clone());
        let facts = div()
            .flex()
            .gap(px(lengths::S_4))
            .text_color(colours::FG_MUTED.hsla())
            .child(mark(
                "ade-review-removed-reviewed",
                div()
                    .flex()
                    .gap(px(lengths::S_2))
                    .child(text(t(cx, space::ADE_REVIEW_REMOVED_REVIEWED_LABEL, &[])))
                    .children(age),
            ))
            .child(mark(
                "ade-review-removed-range",
                div().child(text(range_label(entry, cx))),
            ));
        let body = match &entry.text {
            Some(removed) => mark(
                "ade-review-removed-text",
                div()
                    .id(SharedString::from(format!("ade-review-removed-text-{id}")))
                    .max_h(px(160.0))
                    .overflow_y_scroll()
                    .child(lines(entry, removed)),
            )
            .into_any_element(),
            None => hint(t(cx, space::ADE_REVIEW_REMOVED_NOT_STORED_HINT, &[])),
        };
        mark(
            "ade-review-removed-entry",
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(lengths::S_2))
                .p(px(lengths::S_2))
                .border_1()
                .border_color(colours::BORDER.hsla())
                .text_scale(TextSize::Sm)
                .child(head)
                .child(facts)
                .child(body)
                .when(entry.truncated, |el| {
                    el.child(mark(
                        "ade-review-removed-truncated",
                        div().child(hint(t(cx, space::ADE_REVIEW_REMOVED_TRUNCATED_HINT, &[]))),
                    ))
                }),
        )
        .into_any_element()
    }
}

fn hint(said: String) -> AnyElement {
    div()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(said))
        .into_any_element()
}

fn range_label(entry: &ReviewRemovedEntry, cx: &App) -> String {
    match &entry.range {
        None => t(cx, space::ADE_REVIEW_REMOVED_WHOLE_FILE_LABEL, &[]),
        Some(range) if range.start == range.end => t(
            cx,
            space::ADE_REVIEW_REMOVED_LINE_LABEL,
            &[("line", Arg::Count(range.start))],
        ),
        Some(range) => t(
            cx,
            space::ADE_REVIEW_REMOVED_LINES_LABEL,
            &[
                ("start", Arg::Count(range.start)),
                ("end", Arg::Count(range.end)),
            ],
        ),
    }
}

/// The removed text with its old line numbers; the trailing newline adds no line.
fn lines(entry: &ReviewRemovedEntry, removed: &str) -> gpui::Div {
    let start = entry.range.as_ref().map(|r| r.start);
    let rows = start.into_iter().flat_map(|start| {
        removed
            .strip_suffix('\n')
            .unwrap_or(removed)
            .split('\n')
            .zip(start..)
            .map(|(line, number)| {
                div()
                    .flex()
                    .gap(px(lengths::S_4))
                    .child(
                        div()
                            .w(px(32.0))
                            .flex_none()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(number.to_string())),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_color(colours::ERROR.hsla())
                            .child(text(line.to_owned())),
                    )
            })
    });
    div()
        .flex()
        .flex_col()
        .font_family(DATA_FONT)
        .children(rows)
}

impl Render for Removed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let entries = state.entries().to_vec();
        if entries.is_empty() {
            return div().into_any_element();
        }
        let failed = state.dismiss_failed();
        let count = [("count", Arg::Count(entries.len() as i64))];
        let this = cx.weak_entity();
        let rows: Vec<AnyElement> = entries.iter().map(|e| self.entry(e, cx)).collect();
        let section = disclosure("ade-review-removed-toggle")
            .label(t(cx, space::ADE_REVIEW_REMOVED_HEADER_LABEL, &count))
            .meta(true)
            .shrink(true)
            .open(self.open)
            .on_toggle(move |open, _, cx| {
                this.update(cx, |this, cx| {
                    this.open = open;
                    cx.notify();
                })
                .ok();
            })
            .when(failed, |el| {
                el.child(mark(
                    "ade-review-removed-error",
                    div().child(alert(AlertVariant::Warn).child(text(t(
                        cx,
                        space::ADE_REVIEW_REMOVED_DISMISS_FAILED_BODY,
                        &[],
                    )))),
                ))
            })
            .children(rows);
        mark(
            "ade-review-removed",
            div()
                .id("ade-review-removed-scroll")
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(lengths::S_2))
                .child(section),
        )
        .into_any_element()
    }
}
