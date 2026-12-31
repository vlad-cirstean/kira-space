//! Gallery page of the `lists` family.

use std::rc::Rc;

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div, px,
};

use crate::controls::{RowMenu as _, pressable};
use crate::forms::InputSize;
use crate::icon::icon;
use crate::list::{
    ListHandle, ListRow, drag_ghost, drop_line, measured_list, roving, virtual_list,
};
use crate::mark::{mark, text};
use crate::overlay::surface::Surface as _;
use crate::overlay::{OptionState, option_row};
use crate::picker::{
    BranchItem, ComboboxLabels, PickerOption, ProjectItem, branch_options, branch_picker,
    branch_popover, combobox, panel_popover, picker_popover, project_options, project_picker,
};
use crate::scale::Space;
use crate::style::{Density, FocusRing as _, KiraStyle as _};
use crate::tokens::colours;
use crate::tree::{
    RowShell, TreeNode, drag_count, drop_into, matched_text, pick_row, roomy_row, row_box,
    row_shell, row_shell_marked, row_surface, tree, twisty_button,
};

/// One page: every list widget in every state.
#[derive(IntoElement, Default)]
pub struct Lists;

fn section(title: &'static str, body: impl IntoElement) -> impl IntoElement {
    super::framed(title, 300.0, 220.0, body)
}

/// The rows of a popup list: at rest, under the keys, chosen and disabled.
fn options() -> impl IntoElement {
    let states = [
        ("Rest", OptionState::default()),
        (
            "Under the keys",
            OptionState {
                active: true,
                ..OptionState::default()
            },
        ),
        (
            "Chosen",
            OptionState {
                checked: true,
                ..OptionState::default()
            },
        ),
        (
            "Disabled",
            OptionState {
                disabled: true,
                ..OptionState::default()
            },
        ),
    ];
    let rows = states.into_iter().enumerate().map(|(at, (label, state))| {
        let row = option_row(("gallery-option", at), state, Some(Rc::new(|_, _| {})))
            .list_row()
            .child(text(label));
        mark(format!("gallery-option-{at}"), row)
    });
    div().flex().flex_col().children(rows)
}

/// A tree row as a drop target and as a roomy row, and the count of a drag.
fn drop_rows() -> impl IntoElement {
    let shell = |key: &'static str| RowShell {
        key: key.into(),
        label: "src".into(),
        depth: 0,
        has_children: true,
        expanded: false,
        loading: false,
        selected: false,
        band: None,
    };
    let target = row_shell(&shell("gallery-row-drop"), "Expand".to_owned(), |_, _| {});
    let roomy = row_shell(&shell("gallery-row-roomy"), "Expand".to_owned(), |_, _| {});
    div()
        .child(mark(
            "gallery-row-drop",
            drop_into(target).child(text("drop target")),
        ))
        .child(mark(
            "gallery-row-roomy",
            roomy_row(roomy).child(text("roomy row")),
        ))
        .child(mark("gallery-drag-count", drag_count().child(text("3"))))
}

fn labels() -> ComboboxLabels {
    ComboboxLabels::new("Show more", "Current")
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

/// The row a tree with its own cells builds on.
fn shell_row() -> impl IntoElement {
    let shell = RowShell {
        key: "gallery-shell".into(),
        label: "README.md".into(),
        depth: 1,
        has_children: true,
        expanded: false,
        loading: false,
        selected: false,
        band: None,
    };
    let row = row_shell(&shell, "Expand".to_owned(), |_, _| {});
    let marked = RowShell {
        key: "gallery-shell-marked".into(),
        ..shell
    };
    let own = row_shell_marked(&marked, "gallery-twisty", "Expand".to_owned(), |_, _| {});
    let bare = RowShell {
        key: "gallery-row-surface".into(),
        ..marked
    };
    let surface = row_surface(&bare).child(twisty_button(
        "gallery-twisty-button",
        "gallery-twisty-button".to_owned(),
        "Collapse".into(),
        icon("chevron-down").into_any_element(),
        |_, _| {},
    ));
    div()
        .child(mark(
            "gallery-row-shell",
            row.child(matched_text("README.md", "read")),
        ))
        .child(mark(
            "gallery-row-shell-marked",
            own.child(matched_text("README.md", "me")),
        ))
        .child(mark(
            "gallery-row-surface",
            surface.child(text("README.md")),
        ))
        .child(mark(
            "gallery-pick-row",
            pick_row("gallery-pick-row", 1, false, true).child(text("a review tree row")),
        ))
        .child(mark(
            "gallery-row-box",
            row_box("gallery-row-box", 1, true).child(text("a two-line or group row")),
        ))
}

/// Rows whose heights only layout knows.
fn measured_rows(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = window.use_keyed_state("gallery-measured", cx, |_, _| {
        gpui::ListState::new(20, gpui::ListAlignment::Top, px(0.0))
    });
    measured_list(state.read(cx), |index, _, _| {
        text(format!("Row {index}")).into_any_element()
    })
}

/// Rows a view draws itself: one Tab stop, arrow keys over them, a menu on each.
fn roving_rows(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let handle = window.use_keyed_state("gallery-roving", cx, |_, _| ListHandle::new());
    let handle = handle.read(cx).clone();
    let keys = roving(sample_rows("roving", 4), &handle);
    let rows: Vec<_> = (0..4)
        .map(|index| {
            let key = format!("roving-{index}");
            let focus = keys.stop(&key, cx);
            pressable(SharedString::from(key), &focus, index == 2, None)
                .row_menu(&focus, Rc::new(|_, _, _| {}))
                .focus_ring()
                .pad_x(Space::S5)
                .child(text(format!("Item {index}")))
        })
        .collect();
    div()
        .on_key_down(move |event, window, cx| keys.key_down(event, window, cx))
        .children(rows)
}

impl RenderOnce for Lists {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drawn_rows = section(
            "Rows drawn by the view",
            roving_rows(window, cx).into_any_element(),
        );
        let measured = section(
            "Measured rows",
            measured_rows(window, cx).into_any_element(),
        );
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
                "Tree row shell, matched name",
                div().h(Density::Compact.row_height()).child(shell_row()),
            ))
            .child(section("Drop target, roomy row, drag count", drop_rows()))
            .child(section("Popup list rows", options()))
            .child(section(
                "Tree, collapsed, selection",
                tree("gallery-tree-selected", sample_tree()).selected(Some("readme")),
            ))
            .child(section(
                "Combobox, capped at 5 of 40",
                combobox(
                    "gallery-combobox",
                    (0..40)
                        .map(|i| PickerOption::new(format!("o{i}"), format!("Option {i}")))
                        .collect::<Vec<_>>(),
                    labels(),
                )
                .step(5)
                .placeholder("Search"),
            ))
            .child(section(
                "Drag label and drop line",
                div()
                    .relative()
                    .h(Density::Compact.row_height())
                    .child(mark("gallery-drag-ghost", drag_ghost("main.rs")))
                    .child(mark("gallery-drop-line", drop_line(true, colours::ACCENT))),
            ))
            .child(section(
                "Combobox, loading",
                combobox("gallery-combobox-loading", Vec::new(), labels())
                    .placeholder("Search")
                    .loading("Loading…"),
            ))
            .child(section(
                "Combobox, error",
                combobox("gallery-combobox-error", Vec::new(), labels())
                    .placeholder("Search")
                    .error("Couldn’t load"),
            ))
            .child(section(
                "Combobox, empty",
                combobox("gallery-combobox-empty", Vec::new(), labels())
                    .placeholder("Search")
                    .empty("No options")
                    .without_autofocus(),
            ))
            .child(section(
                "Combobox, custom entry",
                combobox(
                    "gallery-combobox-custom",
                    vec![
                        PickerOption::new("a", "alpha").current(true),
                        PickerOption::new("b", "beta").disabled(true),
                    ],
                    labels(),
                )
                .placeholder("Search")
                .custom(
                    "Use",
                    |text| (text.len() > 12).then(|| "Too long".into()),
                    |_, _, _| {},
                ),
            ))
            .child(section(
                "Project picker",
                project_picker(
                    "gallery-project-picker",
                    project_options(&[
                        ProjectItem {
                            id: "p1".into(),
                            name: "kira-space".into(),
                            path: "~/Work/kira-space".into(),
                            current: true,
                        },
                        ProjectItem {
                            id: "p2".into(),
                            name: "site".into(),
                            path: "~/Work/site".into(),
                            current: false,
                        },
                    ]),
                    labels(),
                )
                .placeholder("Search projects"),
            ))
            .child(section(
                "Branch picker",
                branch_picker(
                    "gallery-branch-picker",
                    branch_options(&[
                        BranchItem {
                            name: "main".into(),
                            current: true,
                            remote: false,
                        },
                        BranchItem {
                            name: "feature/login".into(),
                            current: false,
                            remote: false,
                        },
                        BranchItem {
                            name: "origin/main".into(),
                            current: false,
                            remote: true,
                        },
                    ]),
                    "Local",
                    "Remote",
                    labels(),
                )
                .placeholder("Search branches")
                .custom("Create branch", |_| None, |_, _, _| {}),
            ))
            .child(section(
                "Picker popover",
                picker_popover("gallery-picker-popover", "Choose a branch", |_, _| {
                    combobox(
                        "gallery-picker-popover",
                        vec![
                            PickerOption::new("main", "main"),
                            PickerOption::new("dev", "dev"),
                        ],
                        labels(),
                    )
                    .placeholder("Search")
                })
                .size(InputSize::KiraLg),
            ))
            .child(section(
                "Picker popover, icon only",
                picker_popover("gallery-picker-icon", "Add repository", |_, _| {
                    combobox(
                        "gallery-picker-icon",
                        vec![PickerOption::new("main", "main")],
                        labels(),
                    )
                })
                .icon("repo")
                .icon_only(),
            ))
            .child(section(
                "Branch popover",
                branch_popover("gallery-branch-popover", "main", |_, _| {
                    combobox(
                        "gallery-branch-popover",
                        vec![PickerOption::new("main", "main")],
                        labels(),
                    )
                }),
            ))
            .child(measured)
            .child(section(
                "Tree, compact density",
                tree("gallery-tree-compact", sample_tree())
                    .expanded(["src", "docs"])
                    .density(Density::Compact),
            ))
            .child(drawn_rows)
            .child(section(
                "Panel popover",
                panel_popover("gallery-panel-popover", "Open a panel", |_, _| {
                    text("A body the host closes").into_any_element()
                }),
            ))
    }
}
