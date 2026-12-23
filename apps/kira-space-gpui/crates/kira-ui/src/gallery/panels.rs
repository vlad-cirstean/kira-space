//! Gallery page of the `panels` family.

use gpui::{
    App, Axis, ElementId, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div, px,
};
use gpui_component::input::InputState;

use crate::log::{LogLine, StepState, log_lines, op_log_code_block, op_log_step};
use crate::mark::{mark, text};
use crate::panel::{
    SettingsEntry, SplitPane, TabItem, TabSpec, find_bar, panel, settings_frame, split_panes,
    status_bar, tab_strip, tabs, view_bar, workbench_frame,
};
use crate::style::KiraStyle as _;
use crate::tokens::{Colour, colours};

/// One page: every panel, bar, frame, tab and log widget in every state.
#[derive(IntoElement, Default)]
pub struct Panels;

fn section(title: &'static str, height: f32, body: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(mark(format!("gallery-{title}"), text(title)).heading(2))
        .child(
            div()
                .h(px(height))
                .w(px(520.0))
                .edge()
                .border_1()
                .child(body),
        )
}

fn sample_log() -> Vec<LogLine> {
    let mut lines = vec![
        LogLine::new(0, "stdout", "plain line"),
        LogLine::new(
            1,
            "stdout",
            "\u{1b}[1;32mok\u{1b}[0m built in \u{1b}[2m1.2s\u{1b}[0m",
        ),
        LogLine::new(2, "stderr", "stderr line"),
        LogLine::new(3, "event", "event line"),
        LogLine::new(4, "stdout", "WARN disk almost full"),
        LogLine::new(5, "stdout", "error: could not build"),
        LogLine::new(6, "stdout", "\u{1b}[38;2;230;120;20mtruecolour\u{1b}[0m"),
    ];
    for (i, line) in lines.iter_mut().enumerate() {
        line.ts = Some(format!("12:00:0{i}").into());
    }
    lines
}

impl RenderOnce for Panels {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let find_input = window.use_keyed_state(
            ElementId::Name("gallery-find-input".into()),
            cx,
            InputState::new,
        );
        let many: Vec<LogLine> = (0..300)
            .map(|i| LogLine::new(i, "stdout", format!("line {i}")))
            .collect();
        let strip = vec![
            TabItem::new("pin", "Home").icon("home").pinned(true),
            TabItem::new("a", "main.rs").active(true),
            TabItem::new("b", "scratch").preview(true),
            TabItem::new("c", "notes.md").dirty(true),
            TabItem::new("d", "term")
                .rail(Some(Colour::new(0x2d9cdb, 1.0)))
                .badge("warning", "Needs attention"),
        ];
        let crowded: Vec<TabItem> = (0..30)
            .map(|i| TabItem::new(format!("t{i}"), format!("document {i}")).active(i == 12))
            .collect();
        div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .child(section(
                "Tabs, second selected, third disabled",
                40.0,
                tabs(
                    "gallery-tabs",
                    vec![
                        TabSpec::new("one", "One"),
                        TabSpec::new("two", "Two"),
                        TabSpec::new("three", "Three").disabled(true),
                    ],
                    "two",
                ),
            ))
            .child(section(
                "Tab strip, pinned, preview, dirty, rail, badge",
                40.0,
                tab_strip("gallery-tab-strip", strip),
            ))
            .child(section(
                "Tab strip, overflow",
                40.0,
                tab_strip("gallery-tab-strip-overflow", crowded),
            ))
            .child(section(
                "Split panes, horizontal",
                120.0,
                split_panes(
                    "gallery-split-h",
                    Axis::Horizontal,
                    vec![
                        SplitPane::new(div().p(px(8.0)).child(text("Left")))
                            .size(160.0)
                            .range(80.0, 300.0),
                        SplitPane::new(div().p(px(8.0)).child(text("Right"))),
                    ],
                ),
            ))
            .child(section(
                "Split panes, vertical",
                120.0,
                split_panes(
                    "gallery-split-v",
                    Axis::Vertical,
                    vec![
                        SplitPane::new(div().p(px(8.0)).child(text("Top"))).size(50.0),
                        SplitPane::new(div().p(px(8.0)).child(text("Bottom"))),
                    ],
                ),
            ))
            .child(section(
                "Panel with action",
                120.0,
                panel("gallery-panel", "Changes")
                    .action(div().child(text("2")))
                    .body(div().p(px(8.0)).child(text("Body"))),
            ))
            .child(section(
                "View bar, subtitle and action",
                60.0,
                view_bar("gallery-view-bar", "Repository")
                    .subtitle("main")
                    .action(div().child(text("Refresh"))),
            ))
            .child(section(
                "Status bar",
                40.0,
                status_bar("gallery-status-bar")
                    .left(text("Ready"))
                    .right(text("Ln 1, Col 1")),
            ))
            .child(section(
                "Settings frame, nested entry selected",
                160.0,
                settings_frame(
                    "gallery-settings",
                    vec![
                        SettingsEntry {
                            id: "general".into(),
                            label: "General".into(),
                            depth: 0,
                        },
                        SettingsEntry {
                            id: "appearance".into(),
                            label: "Appearance".into(),
                            depth: 1,
                        },
                    ],
                    "appearance",
                )
                .content(div().p(px(8.0)).child(text("Section"))),
            ))
            .child(section(
                "Workbench frame",
                220.0,
                workbench_frame("gallery-workbench")
                    .title_bar(div().px(px(8.0)).child(text("Kira")))
                    .sidebar(div().p(px(8.0)).child(text("Files")))
                    .tabs(tab_strip(
                        "gallery-workbench-tabs",
                        vec![TabItem::new("w", "main.rs").active(true)],
                    ))
                    .main(div().p(px(8.0)).child(text("Editor")))
                    .bottom(div().p(px(8.0)).child(text("Output")))
                    .status(status_bar("gallery-workbench-status").left(text("Ready")))
                    .sidebar_width(120.0),
            ))
            .child(section(
                "Find bar",
                40.0,
                find_bar("gallery-find-bar", &find_input, "3 of 12"),
            ))
            .child(section(
                "Log lines, ANSI, levels, numbers, timestamps, needle",
                180.0,
                log_lines("gallery-log", sample_log(), "No output")
                    .levels(true)
                    .line_numbers(true)
                    .timestamps(true)
                    .needle("line"),
            ))
            .child(section(
                "Log lines, 300 lines following the tail",
                140.0,
                log_lines("gallery-log-many", many, "No output"),
            ))
            .child(section(
                "Log lines, truncated",
                100.0,
                log_lines("gallery-log-truncated", sample_log(), "No output")
                    .truncated("Older output was dropped"),
            ))
            .child(section(
                "Log lines, empty",
                60.0,
                log_lines("gallery-log-empty", Vec::new(), "No output"),
            ))
            .child(section(
                "Log lines, error",
                60.0,
                log_lines("gallery-log-error", Vec::new(), "No output").error("Couldn’t load"),
            ))
            .child(section(
                "Operation log steps",
                140.0,
                div()
                    .child(op_log_step(
                        "gallery-step-running",
                        "Build",
                        StepState::Running,
                    ))
                    .child(
                        op_log_step("gallery-step-done", "Fetch", StepState::Done)
                            .detail("origin")
                            .duration("1.2 s"),
                    )
                    .child(
                        op_log_step("gallery-step-failed", "Push", StepState::Failed)
                            .detail("rejected"),
                    )
                    .child(op_log_step(
                        "gallery-step-cancelled",
                        "Merge",
                        StepState::Cancelled,
                    )),
            ))
            .child(section(
                "Operation log code block",
                100.0,
                div()
                    .child(op_log_code_block(
                        "gallery-code",
                        "git fetch --all\ngit status",
                    ))
                    .child(
                        op_log_code_block("gallery-code-error", "fatal: not a git repository")
                            .error(true),
                    ),
            ))
            .bg(colours::BG.hsla())
    }
}
