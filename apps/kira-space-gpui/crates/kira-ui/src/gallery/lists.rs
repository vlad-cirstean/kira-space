//! Gallery page of the `lists` family.

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div, px,
};

use crate::list::{ListRow, virtual_list};
use crate::mark::{mark, text};
use crate::style::{Density, KiraStyle as _};
use crate::tokens::colours;
use crate::tree::{TreeNode, tree};

/// One page: every list widget in every state.
#[derive(IntoElement, Default)]
pub struct Lists;

fn section(title: &'static str, body: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(mark(format!("gallery-{title}"), text(title)).heading(2))
        .child(
            div()
                .h(px(140.0))
                .w(px(280.0))
                .edge()
                .border_1()
                .child(body),
        )
}

pub(crate) fn sample_rows(prefix: &str, count: usize) -> Vec<ListRow> {
    (0..count)
        .map(|i| {
            ListRow::new(format!("{prefix}-{i}"), format!("{prefix}-row-{i}"))
                .label(format!("Item {i}"))
                .disabled(i == 2)
        })
        .collect()
}

pub(crate) fn sample_tree() -> Vec<TreeNode> {
    vec![
        TreeNode::new("src", "src").children(vec![
            TreeNode::new("src/lib", "lib.rs").icon("file"),
            TreeNode::new("src/ui", "ui").children(vec![TreeNode::new("src/ui/a", "a.rs")]),
            TreeNode::new("src/off", "off.rs").disabled(true),
        ]),
        TreeNode::new("docs", "docs").children(vec![TreeNode::new("docs/a", "a.md")]),
        TreeNode::new("readme", "README.md"),
    ]
}

impl RenderOnce for Lists {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let row = |label: SharedString, testid: SharedString| {
            mark(testid, div().px(px(8.0)).child(text(label)))
        };
        let plain = virtual_list(
            "gallery-list",
            sample_rows("plain", 200),
            Density::Comfortable.row_height(),
            move |ctx, _, _| {
                let element = row(
                    format!("Item {}", ctx.index).into(),
                    format!("plain-row-{}", ctx.index).into(),
                )
                .selected(ctx.active)
                .focused(ctx.active && ctx.focused);
                if ctx.active {
                    div()
                        .size_full()
                        .bg(colours::SELECT.hsla())
                        .child(element)
                        .into_any_element()
                } else {
                    div().size_full().child(element).into_any_element()
                }
            },
        );
        let compact = virtual_list(
            "gallery-list-compact",
            sample_rows("compact", 6),
            Density::Compact.row_height(),
            |ctx, _, _| {
                mark(
                    format!("compact-row-{}", ctx.index),
                    div().px(px(8.0)).child(text(format!("Item {}", ctx.index))),
                )
                .into_any_element()
            },
        );
        div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .child(section("List, 200 rows, row 2 disabled", plain))
            .child(section("List, compact density", compact))
            .child(section(
                "Tree, src open",
                tree("gallery-tree", sample_tree()).expanded(["src"]),
            ))
            .child(section(
                "Tree, collapsed, selection",
                tree("gallery-tree-selected", sample_tree()).selected(Some("readme")),
            ))
            .child(section(
                "Tree, compact density",
                tree("gallery-tree-compact", sample_tree())
                    .expanded(["src", "docs"])
                    .density(Density::Compact),
            ))
    }
}
