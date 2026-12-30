//! Gallery page of the `panels` family.

use std::rc::Rc;

use gpui::{
    App, Axis, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Toggled, Window, div, px,
};
use gpui_component::input::InputState;

use crate::controls::{
    LinkLook, TINT, Tone, clipped, clipped_tip, close_button, copy_button, cut, data_of, data_text,
    failure_words_of, field_help, filled_mark, focus_for, glyph_line, hint, hint_of, inked,
    inked_medium, inked_semibold, link_words, muted, muted_sm, note, press_face, remove_button,
    reset_button, ring_mark, show_more, sized, spinner_line, text_with_data, tint, toned,
    toned_icon, tool_button,
};
use crate::forms::section_heading;
use crate::icon::icon;
use crate::layout::{
    Ground, Separator, Side, body_box, column, data_column, data_line, pane_root, row, ruled,
    ruled_row, separator, title_band,
};
use crate::list::{list_box, list_row, row_action};
use crate::log::{LogLine, StepState, log_lines, op_log_code_block, op_log_step};
use crate::mark::{mark, text};
use crate::panel::{
    FindLabels, FindOptions, GripPaint, SettingsEntry, SplitPane, StripSize, TabItem, TabSpec,
    ToolbarKind, detail_header, find_bar, pane_frame, pane_well, panel, resize_grip,
    settings_frame, split_panes, status_bar, status_line, tab_chip, tab_strip, tabs, toolbar,
    workbench_frame,
};
use crate::scale::{Dot, Height, IconSize, Space, Width};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{Colour, colours};

/// One page: every panel, bar, frame, tab and log widget in every state.
#[derive(IntoElement, Default)]
pub struct Panels;

fn section(title: &'static str, height: f32, body: impl IntoElement) -> impl IntoElement {
    super::framed(title, 460.0, height, body)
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

fn toolbars() -> impl IntoElement {
    let button = |id: &'static str| tool_button(id, "refresh", "Refresh");
    column(Space::S1)
        .child(
            toolbar()
                .testid("gallery-toolbar")
                .child(text("Plain"))
                .end(button("gallery-toolbar-refresh")),
        )
        .child(
            toolbar()
                .testid("gallery-toolbar-bordered")
                .kind(ToolbarKind::Bordered)
                .band(tint(colours::PROGRESS_FILL, TINT))
                .child(text("Bordered, banded")),
        )
        .child(
            toolbar()
                .testid("gallery-toolbar-panel")
                .kind(ToolbarKind::Panel)
                .child(text("Panel row one"))
                .child(text("Panel row two")),
        )
        .child(
            toolbar()
                .testid("gallery-toolbar-popover")
                .kind(ToolbarKind::Popover)
                .child(text("Popover"))
                .end(close_button("gallery-close", "Close")),
        )
        .child(
            toolbar()
                .testid("gallery-toolbar-footer")
                .kind(ToolbarKind::Footer)
                .child(text("Footer")),
        )
        .child(
            toolbar()
                .testid("gallery-toolbar-window-footer")
                .kind(ToolbarKind::WindowFooter)
                .child(text("Window footer")),
        )
}

fn buttons() -> impl IntoElement {
    row(Space::S2)
        .child(tool_button("gallery-tool", "add", "Add").tip_chord("Cmd+N"))
        .child(tool_button("gallery-tool-pressed", "filter", "Filter").pressed(true))
        .child(remove_button("gallery-row-remove", "trash", "Remove row"))
        .child(reset_button("gallery-reset", "Reset", false))
        .child(reset_button("gallery-reset-default", "Reset", true))
        .child(copy_button("gallery-copy", "Copy", |_| "kira".to_owned()))
        .child(separator(Separator::Rule))
        .child(separator(Separator::Gap))
        .child(show_more("gallery-show-more", "Show more"))
        .child(tab_chip("gallery-tab-chip", "Chip".into(), true, |_, _| {}))
        .child(ring_mark(Dot::Lg.px(), colours::INFO, true).child(text("z")))
        .child(filled_mark(Dot::Lg.px(), colours::WARN).child(text("!")))
}

fn quiet_text() -> impl IntoElement {
    column(Space::S2)
        .child(mark("gallery-muted", muted("Muted")))
        .child(mark("gallery-muted-sm", muted_sm("Muted, small")))
        .child(mark("gallery-hint", hint("A hint")))
        .child(mark("gallery-field-help", field_help("What a field takes")))
        .child(mark("gallery-note", note(Tone::Warn, "A warning")))
        .child(mark("gallery-toned", toned(Tone::Warn, "A failure")))
        .child(mark("gallery-data", data_text("A value")))
        .child(mark(
            "gallery-failure-words-of",
            failure_words_of(text("A failed read")),
        ))
        .child(mark("gallery-sized", sized(TextSize::Lg, "A figure")))
        .child(mark(
            "gallery-toned-icon",
            toned_icon(Tone::Error, "error", IconSize::Sm),
        ))
        .child(mark(
            "gallery-inked",
            inked(colours::SYNTAX_KEYWORD, "select"),
        ))
        .child(mark("gallery-data-of", data_of(text("A value"))))
        .child(mark(
            "gallery-clipped-tip",
            clipped_tip("gallery-clipped-tip-text", "A line cut where its box ends"),
        ))
        .child(mark("gallery-spinner-line", spinner_line("Starting")))
        .child(mark(
            "gallery-hint-of",
            hint_of(text_with_data("A hint", "hint")),
        ))
        .child(mark(
            "gallery-inked-medium",
            inked_medium(colours::SYNTAX_KEYWORD, "58 %"),
        ))
        .child(mark(
            "gallery-inked-semibold",
            inked_semibold(colours::SYNTAX_KEYWORD, "GET"),
        ))
        .child(mark(
            "gallery-clipped",
            clipped("A path too long for its box: crates/kira-ui/src/controls/quiet.rs")
                .wide(Width::W120),
        ))
        .child(mark(
            "gallery-cut",
            cut("A value cut at its box's edge, with no ellipsis").wide(Width::W120),
        ))
        .child(mark(
            "gallery-glyph-line",
            glyph_line("error", "Connection refused", colours::ERROR),
        ))
}

fn bands() -> impl IntoElement {
    column(Space::S2)
        .child(mark(
            "gallery-title-band",
            title_band().child(text("A window")),
        ))
        .child(mark(
            "gallery-ruled",
            ruled(Side::Bottom, Space::S1, None).child(text("Ruled off")),
        ))
        .child(mark(
            "gallery-ruled-row",
            ruled_row(Side::Top, Space::S2, colours::BG_CHROME.hsla())
                .child(text("Ruled off"))
                .child(muted("in a row")),
        ))
        .children(
            [
                ("gallery-pane-base", Ground::Base),
                ("gallery-pane-chrome", Ground::Chrome),
                ("gallery-pane-elevated", Ground::Elevated),
            ]
            .map(|(id, ground)| {
                div()
                    .tall(Height::Row)
                    .child(mark(id, pane_root(ground).child(text("A pane"))))
            }),
        )
        .child(mark(
            "gallery-data-column",
            data_column(Space::S0)
                .child(text("PATH=/usr/bin"))
                .child(text("HOME=/root")),
        ))
        .child(mark(
            "gallery-body-box",
            body_box().child(text("Words on the body line")),
        ))
        .child(mark(
            "gallery-data-line",
            data_line(Space::S2)
                .child(text("git"))
                .child(text("status")),
        ))
}

fn header() -> impl IntoElement {
    detail_header("gallery-detail-header", "kira-space")
        .icon("repo")
        .eyebrow(text("Repository"))
        .meta(text("main"))
        .action(tool_button("gallery-header-refresh", "refresh", "Refresh"))
        .description(text("The title strip of a detail pane."))
        .child(text("Body"))
}

fn headings() -> impl IntoElement {
    column(Space::S1)
        .child(section_heading("Changes").count(3))
        .child(section_heading("Connections").count(2).banded())
        .child(section_heading("Stashes").collapsible("gallery-heading-fold", true, |_, _| {}))
        .child(
            section_heading("chapter/v0.4.6")
                .data()
                .flush()
                .action(tool_button("gallery-heading-add", "add", "Add")),
        )
        .child(
            div().w(Width::W20.px()).child(
                section_heading("Branches")
                    .flush()
                    .wrapping()
                    .action(tool_button(
                        "gallery-heading-pick",
                        "repo",
                        "Add repository",
                    ))
                    .action(tool_button("gallery-heading-branch", "add", "Add branch")),
            ),
        )
}

fn list_boxes() -> impl IntoElement {
    let rows = (0..12).map(|i| text(format!("Kind {i}")));
    list_box("gallery-list-box", Height::ListSm).children(rows)
}

fn list_rows() -> impl IntoElement {
    column(Space::S1)
        .child(
            list_row("gallery-item", "main.rs")
                .leading(icon("file").sized(IconSize::Sm))
                .note("+2")
                .meta(text("2 KB"))
                .selected(true),
        )
        .child(
            list_row("gallery-item-action", "notes.md")
                .action(tool_button("gallery-item-remove", "trash", "Remove"))
                .row_menu(|_, _, _| {}),
        )
        .child(
            list_row("gallery-item-check", "Scripts")
                .check(Toggled::Mixed, |_, _, _| {})
                .meta(text("2/5")),
        )
        .child(
            list_row("gallery-item-ink", "Couldn’t load")
                .ink(colours::ERROR)
                .height(Height::ControlLg),
        )
        .child(
            list_row("gallery-item-body", "Two lines").body(
                column(Space::S0)
                    .child(text("Two lines"))
                    .child(muted_sm("in place of the title")),
            ),
        )
        .child(row_action(tool_button(
            "gallery-row-action",
            "edit",
            "Rename",
        )))
}

/// What a click changes on the page: the strip's tabs and the chosen tab of the list.
struct PanelsState {
    strip: Vec<TabItem>,
    selected: SharedString,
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
        let state = window.use_keyed_state(ElementId::Name("gallery-panels".into()), cx, |_, _| {
            PanelsState {
                strip: vec![
                    TabItem::new("pin", "Home").icon("home").pinned(true),
                    TabItem::new("a", "main.rs").active(true),
                    TabItem::new("b", "scratch").preview(true),
                    TabItem::new("c", "notes.md"),
                    TabItem::new("d", "term")
                        .rail(Some(Colour::new(0x2d9cdb, 1.0)))
                        .badge("warning", "Needs attention"),
                ],
                selected: "two".into(),
            }
        });
        let (strip, selected) = {
            let s = state.read(cx);
            (s.strip.clone(), s.selected.clone())
        };
        let (activate, close, choose) = (state.clone(), state.clone(), state.clone());
        let grip = focus_for(&"gallery-grip".into(), window, cx);
        let centred = focus_for(&"gallery-grip-centred".into(), window, cx);
        let face = focus_for(&"gallery-press-face".into(), window, cx);
        let link = focus_for(&"gallery-link".into(), window, cx);
        let crowded: Vec<TabItem> = (0..30)
            .map(|i| {
                TabItem::new(format!("t{i}"), format!("document {i}"))
                    .active(i == 12)
                    .dirty(i == 14)
            })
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
                        TabSpec::new("two", "Two").count(2).count_tone(Tone::Error),
                        TabSpec::new("three", "Three").disabled(true),
                    ],
                    selected,
                )
                .on_select(move |id, _, cx| {
                    choose.update(cx, |s, cx| {
                        s.selected = id.to_owned().into();
                        cx.notify();
                    });
                }),
            ))
            .child(section(
                "Tab strip, pinned, preview, dirty, rail, badge",
                40.0,
                tab_strip("gallery-tab-strip", strip)
                    .on_activate(move |id, _, cx| {
                        activate.update(cx, |s, cx| {
                            for tab in &mut s.strip {
                                tab.active = tab.id == id;
                            }
                            cx.notify();
                        });
                    })
                    .on_close(move |id, _, cx| {
                        close.update(cx, |s, cx| {
                            s.strip.retain(|tab| tab.id != id);
                            cx.notify();
                        });
                    }),
            ))
            .child(section(
                "Tab strip, compact",
                40.0,
                tab_strip(
                    "gallery-tab-strip-compact",
                    vec![
                        TabItem::new("one", "Result 1").icon("table").active(true),
                        TabItem::new("two", "Result 2").icon("table"),
                    ],
                )
                .size(StripSize::Compact)
                .on_close(|_, _, _| {}),
            ))
            .child(section(
                "Status line, pane well",
                120.0,
                column(Space::S0)
                    .size_full()
                    .child(status_line(Tone::Muted).child(text("12 of 40 lines")))
                    .child(status_line(Tone::Error).child(text("Exited with code 1")))
                    .child(pane_well(pane_frame(text("A pane in its well")))),
            ))
            .child(section(
                "Press face and link words",
                40.0,
                row(Space::S2)
                    .child(press_face("gallery-press-face", &face, "A chip", |_, _| {}))
                    .child(link_words(
                        "gallery-link",
                        "gallery-link",
                        "Open the page",
                        LinkLook::Line,
                        &link,
                        Rc::new(|_, _| {}),
                    )),
            ))
            .child(section(
                "Tab strip, overflow",
                40.0,
                tab_strip("gallery-tab-strip-overflow", crowded),
            ))
            .child(section(
                "Log lines, ANSI, levels, numbers, timestamps, needle",
                180.0,
                log_lines(
                    "gallery-log",
                    sample_log(),
                    "No output yet.",
                    "Jump to latest",
                )
                .levels(true)
                .line_numbers(true)
                .timestamps(true)
                .needle("line"),
            ))
            .child(section(
                "Log lines, 300 lines following the tail",
                140.0,
                log_lines("gallery-log-many", many, "No output yet.", "Jump to latest"),
            ))
            .child(section(
                "Log lines, truncated",
                100.0,
                log_lines(
                    "gallery-log-truncated",
                    sample_log(),
                    "No output yet.",
                    "Jump to latest",
                )
                .truncated("Earlier output dropped"),
            ))
            .child(section(
                "Log lines, empty",
                60.0,
                log_lines(
                    "gallery-log-empty",
                    Vec::new(),
                    "No output yet.",
                    "Jump to latest",
                ),
            ))
            .child(section(
                "Log lines, error",
                60.0,
                log_lines(
                    "gallery-log-error",
                    Vec::new(),
                    "No output yet.",
                    "Jump to latest",
                )
                .error("Couldn’t load"),
            ))
            .child(section(
                "Split panes, horizontal",
                120.0,
                split_panes(
                    "gallery-split-h",
                    Axis::Horizontal,
                    vec![
                        SplitPane::new(div().p(px(8.0)).child(text("Left")))
                            .divider_label("Left")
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
                        SplitPane::new(div().p(px(8.0)).child(text("Top")))
                            .divider_label("Top")
                            .size(50.0)
                            .min_size(20.0),
                        SplitPane::new(div().p(px(8.0)).child(text("Bottom"))).min_size(20.0),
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
                find_bar(
                    "gallery-find",
                    &find_input,
                    "3 of 12",
                    FindLabels::new("Previous", "Next", "Close", "Find", "Clear search").toggles(
                        "Match case",
                        "Whole word",
                        "Regex",
                    ),
                )
                .options(FindOptions::default(), |_, _, _| {}),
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
            .child(section(
                "Pane frame",
                80.0,
                pane_frame(text("A pane's box")),
            ))
            .child(section("Toolbar kinds", 200.0, toolbars()))
            .child(section(
                "Column grip",
                40.0,
                div()
                    .relative()
                    .size_full()
                    .child(text("Column"))
                    .child(resize_grip(
                        (gpui::Axis::Horizontal, GripPaint::Whole),
                        "gallery-grip",
                        "Resize the column",
                        &grip,
                        (),
                        |_, _, _| {},
                    )),
            ))
            .child(section(
                "Column grip, centred line",
                40.0,
                div()
                    .relative()
                    .size_full()
                    .child(text("Column"))
                    .child(resize_grip(
                        (
                            gpui::Axis::Horizontal,
                            GripPaint::Centred(Space::S1.px(), "gallery-grip-line"),
                        ),
                        "gallery-grip-centred",
                        "Resize the column",
                        &centred,
                        (),
                        |_, _, _| {},
                    )),
            ))
            .child(section("Tool buttons", 60.0, buttons()))
            .child(section("Quiet text and separators", 192.0, quiet_text()))
            .child(section("Bands and data lines", 220.0, bands()))
            .child(section("Detail header", 180.0, header()))
            .child(section("Section headings", 100.0, headings()))
            .child(section("List rows", 212.0, list_rows()))
            .child(section("List box", 212.0, list_boxes()))
            .child(section(
                "Panel with start slot",
                60.0,
                panel("gallery-panel-start", "Changes").start(text("Files")),
            ))
            .bg(colours::BG.hsla())
    }
}
