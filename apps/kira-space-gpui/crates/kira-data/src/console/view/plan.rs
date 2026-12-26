//! The plan result: verdict, issues, the node tree and the raw `EXPLAIN` output.

use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{CardVariant, Tone, card, data_text, muted_sm, toned_of};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::row;
use kira_ui::scale::{IconSize, RAW_PLAN_H};
use kira_ui::style::KiraStyle as _;
use kira_ui::{Space, column};
use std::collections::HashSet;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled, Window, div, px,
};
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::format::{count_float, system_locale};
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::{icon, mark, text};
use kira_wire::queryplan::{Node, Plan};

use super::ConsoleView;
use crate::console::run::PlanResult;
use crate::view::{say, say_with};

/// What the user opened in the shown plan, by result `seq`.
#[derive(Default)]
pub(crate) struct PlanUi {
    collapsed: HashSet<(u64, String)>,
    raw: Option<(u64, Entity<Editor>)>,
}

/// `Estimated to read N rows`, the figure every verdict carries.
pub(super) fn rows_line(rows: f64, cx: &gpui::App) -> String {
    let args = [("count", Arg::from(rows as i64))];
    say_with(studio::CONSOLE_PLAN_ESTIMATED_ROWS_STATUS, &args, cx)
}

fn verdict(result: &PlanResult, cx: &gpui::App) -> String {
    let plan = &result.plan;
    let Some(rows) = plan.estimated_rows_read else {
        let body = if plan.kind == "sqlite" {
            studio::CONSOLE_PLAN_SQLITE_NO_ESTIMATE_BODY
        } else {
            studio::CONSOLE_PLAN_NO_ESTIMATE_BODY
        };
        return say(body, cx).to_string();
    };
    if !plan.over_threshold {
        return rows_line(rows, cx);
    }
    let threshold = kira_i18n::format::count(&system_locale(), result.threshold_rows);
    let args = [
        ("count", Arg::from(rows as i64)),
        ("threshold", Arg::from(threshold)),
    ];
    say_with(studio::CONSOLE_PLAN_OVER_THRESHOLD_STATUS, &args, cx)
}

fn native_cost(plan: &Plan, cx: &gpui::App) -> Option<String> {
    let cost = plan.native_cost.as_ref()?;
    let label = match &*cost.unit.0 {
        "postgres-planner" => studio::CONSOLE_PLAN_COST_POSTGRES_LABEL,
        "mysql-cost" => studio::CONSOLE_PLAN_COST_MYSQL_LABEL,
        "mariadb-cost" => studio::CONSOLE_PLAN_COST_MARIADB_LABEL,
        _ => common::COST_LABEL,
    };
    let value = count_float(&system_locale(), cost.value);
    Some(say_with(label, &[("value", Arg::from(value))], cx))
}

/// The nodes in reading order, skipping what a closed node holds.
fn flatten<'a>(
    node: &'a Node,
    id: String,
    depth: usize,
    closed: &dyn Fn(&str) -> bool,
    out: &mut Vec<(&'a Node, usize, String)>,
) {
    let open = !closed(&id);
    out.push((node, depth, id.clone()));
    if !open {
        return;
    }
    for (at, child) in node.children.iter().enumerate() {
        flatten(child, format!("{id}.{at}"), depth + 1, closed, out);
    }
}

fn line(warn: bool, glyph: &'static str, calm: Tone, words: String) -> gpui::Div {
    let body = row(Space::S2)
        .items_start()
        .child(icon(if warn { "warning" } else { glyph }))
        .child(text(words));
    toned_of(if warn { Tone::Warn } else { calm }, body)
}

impl ConsoleView {
    fn toggle_raw(&mut self, seq: u64, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.plan.raw.take().is_none_or(|(held, _)| held != seq) {
            let options = EditorOptions {
                // SQLite answers tab-separated text and ClickHouse adds a block of its own.
                language: if matches!(self.kind.as_str(), "postgres" | "mysql" | "mariadb") {
                    EditorLanguage::Json
                } else {
                    EditorLanguage::Text
                },
                label: say(studio::CONSOLE_PLAN_RAW_ARIA, cx),
                readonly: true,
                ..EditorOptions::default()
            };
            let editor = Editor::new(options, raw.to_owned(), window, cx);
            self.plan.raw = Some((seq, editor));
        }
        cx.notify();
    }

    fn plan_node(
        &self,
        seq: u64,
        node: &Node,
        depth: usize,
        id: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = (seq, id);
        let open = !self.plan.collapsed.contains(&key);
        let view = cx.entity();
        let twisty = (!node.children.is_empty()).then(|| {
            action_button(format!("explain-twisty-{}", key.1))
                .icon(if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                })
                .variant(ButtonVariant::Toolbar)
                .on_press(move |_, cx| {
                    let key = key.clone();
                    view.update(cx, |view, cx| {
                        if !view.plan.collapsed.remove(&key) {
                            view.plan.collapsed.insert(key);
                        }
                        cx.notify();
                    });
                })
        });
        // A leaf keeps the twisty's room, so the labels line up.
        let slot = div()
            .flex()
            .flex_none()
            .justify_center()
            .w(IconSize::Md.px())
            .children(twisty);
        let mut row = row(Space::S3)
            .flex_wrap()
            .pl(Space::S3.px() + Space::S6.px() * depth as f32)
            .child(slot)
            .child(data_text(node.label.clone()));
        if let Some(rows) = node.estimated_rows {
            let args = [("count", Arg::from(rows as i64))];
            row = row.child(muted_sm(say_with(
                studio::CONSOLE_PLAN_NODE_ROWS_LABEL,
                &args,
                cx,
            )));
        }
        if let Some(cost) = &node.cost {
            let value = count_float(&system_locale(), cost.total);
            let args = [("value", Arg::from(value))];
            row = row.child(muted_sm(say_with(common::COST_LABEL, &args, cx)));
        }
        if !node.detail.is_empty() {
            row = row.child(muted_sm(node.detail.clone()).font_data());
        }
        if !node.metrics.is_empty() {
            let metrics: Vec<String> = node
                .metrics
                .iter()
                .map(|m| format!("{}: {}", m.label, m.value))
                .collect();
            row = row.child(muted_sm(metrics.join(" · ")));
        }
        mark("explain-plan-node", row).into_any_element()
    }

    pub(super) fn plan_view(
        &mut self,
        seq: u64,
        result: &PlanResult,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let plan = &result.plan;
        let verdict = line(plan.over_threshold, "check", Tone::Ok, verdict(result, cx));
        let mut head = row(Space::S4).flex_wrap().child(
            mark("explain-verdict", verdict)
                .data("over-threshold", plan.over_threshold.to_string()),
        );
        if let Some(cost) = native_cost(plan, cx) {
            let tip = say(studio::CONSOLE_PLAN_NATIVE_COST_TOOLTIP, cx);
            let cost = div()
                .id(("explain-native-cost", seq))
                .delayed_tooltip(tooltip(tip, None))
                .child(muted_sm(cost));
            head = head.child(mark("explain-native-cost", cost));
        }
        let issues = if plan.issues.is_empty() {
            let none = say(studio::CONSOLE_PLAN_NO_ISSUES_EMPTY, cx);
            mark("explain-no-issues", div().child(text(none))).into_any_element()
        } else {
            let rows = plan
                .issues
                .iter()
                .map(|i| line(i.severity == "warn", "info", Tone::Muted, i.message.clone()));
            let list = column(Space::S2).children(rows);
            mark("explain-issues", list).into_any_element()
        };
        let closed = |id: &str| self.plan.collapsed.contains(&(seq, id.to_owned()));
        let mut nodes = Vec::new();
        flatten(&plan.root, "0".into(), 0, &closed, &mut nodes);
        let mut tree = column(Space::S0);
        for (node, depth, id) in nodes {
            tree = tree.child(self.plan_node(seq, node, depth, id, cx));
        }
        let shown = self
            .plan
            .raw
            .as_ref()
            .filter(|(held, _)| *held == seq)
            .map(|(_, editor)| editor.clone());
        let view = cx.entity();
        let raw = plan.raw.clone();
        let toggle = action_button("explain-raw-toggle")
            .icon("code")
            .name(say(studio::CONSOLE_PLAN_RAW_ARIA, cx))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .pressed(shown.is_some())
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.toggle_raw(seq, &raw, window, cx));
            });
        let body = column(Space::S4)
            .id(("explain-result", seq))
            .size_full()
            .overflow_y_scroll()
            .pad(Space::S4)
            .child(head)
            .child(mark(
                "explain-statement",
                muted_sm(result.statement.clone()).font_data(),
            ))
            .child(issues)
            .child(card(CardVariant::List).testid("explain-tree").child(tree))
            .child(
                row(Space::S2)
                    .items_center()
                    .child(toggle)
                    .child(text(say(common::RAW_LABEL, cx))),
            )
            .children(shown.map(|editor| {
                mark(
                    "explain-raw",
                    div().h(px(RAW_PLAN_H)).flex_none().child(editor),
                )
            }))
            .thumbs();
        mark("explain-result-view", div().size_full().child(body)).into_any_element()
    }
}
