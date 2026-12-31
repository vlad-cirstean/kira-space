//! Gallery page of the `controls` family: every widget in every state.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, FocusHandle, Image, ImageFormat, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div, px,
};

use crate::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, CardVariant, ChipVariant,
    DISABLED_ALPHA, DotShape, Face, FaceKind, Hue, InlineKind, KeyValueColumns, KeyValueDensity,
    Outline, Press, QueryLabels, QueryState, QueryVariant, ScriptState, SpinnerIcon, Tone,
    action_button, alert, badge, branch_chip, card, chip, clamped, clipped_inked, clipped_medium,
    code_block, colour_chip, colour_dot, detail_section, disclosure, empty_state, error_alert,
    error_alert_around, error_chip, flush_detail_section, focus_for, full_error, glyph_line_sm,
    icon_button, inked_of, inline_state, kbd, key_value_list, key_value_row, medium_of, meter,
    module_start, muted_label, muted_label_noted, muted_of, muted_sm_of, muted_xs_of,
    named_value_chip, note_of, path_chip, path_line, picker_trigger, press, progress,
    progress_toned, query_view, quoted, remark, row_error, save_error, script_progress, shaped_dot,
    sized_of, skeleton, sparkline, spinner, split_button, status_dot, status_letter, subtle,
    swatch, toned_of, ui_of, unbroken, value_button, value_chip,
};
use crate::icon::app_icon;
use crate::mark::{mark, text};
use crate::scale::{Height, SHARE_BAR_H, USAGE_BAR_H, Width};
use crate::style::{KiraStyle as _, TextSize, row_height};
use crate::table::{
    Cell, ColumnWidth, column_heads, table, table_column, table_head, table_line, table_row,
};
use crate::tokens::{colours, lengths};

/// The widgets this page draws, one name per public widget of `controls`.
pub const WIDGETS: &[&str] = &[
    "action_button",
    "icon_button",
    "split_button",
    "picker_trigger",
    "badge",
    "branch_chip",
    "path_chip",
    "value_chip",
    "named_value_chip",
    "colour_chip",
    "colour_dot",
    "status_dot",
    "shaped_dot",
    "sparkline",
    "kbd",
    "spinner",
    "progress",
    "progress_toned",
    "script_progress",
    "skeleton",
    "card",
    "detail_section",
    "flush_detail_section",
    "query_view",
    "alert",
    "save_error",
    "empty_state",
    "error_alert",
    "module_start",
    "inline_state",
    "disclosure",
    "key_value_list",
    "key_value_row",
    "code_block",
    "table",
    "value_button",
    "clipped_medium",
    "glyph_line_sm",
    "muted_xs_of",
    "muted_sm_of",
    "ui_of",
    "toned_of",
    "inked_of",
    "sized_of",
    "subtle",
    "muted_label",
    "muted_label_noted",
    "path_line",
    "error_chip",
    "full_error",
    "row_error",
    "error_alert_around",
    "clipped_inked",
    "medium_of",
    "muted_of",
    "note_of",
    "quoted",
    "remark",
    "status_letter",
    "spinner_line",
    "swatch",
];

/// A labelled row of states.
pub(crate) fn section(title: &'static str, items: Vec<AnyElement>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_3))
        .child(
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(title)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(lengths::S_4))
                .children(items),
        )
}

pub struct ControlsGallery {
    open: bool,
    /// The cell of "States" pressed last.
    last: Option<&'static str>,
}

impl ControlsGallery {
    pub fn new() -> Self {
        Self {
            open: true,
            last: None,
        }
    }
}

impl Default for ControlsGallery {
    fn default() -> Self {
        Self::new()
    }
}

const VARIANTS: [ButtonVariant; 10] = [
    ButtonVariant::Ghost,
    ButtonVariant::Link,
    ButtonVariant::LinkMeta,
    ButtonVariant::Toolbar,
    ButtonVariant::Dialog,
    ButtonVariant::DialogPrimary,
    ButtonVariant::DialogApprove,
    ButtonVariant::DialogDeny,
    ButtonVariant::DialogDanger,
    ButtonVariant::Title,
];

const SIZES: [ButtonSize; 10] = [
    ButtonSize::IconSm,
    ButtonSize::Kira,
    ButtonSize::KiraLg,
    ButtonSize::KiraIcon,
    ButtonSize::Status,
    ButtonSize::Touch,
    ButtonSize::TouchIcon,
    ButtonSize::Inline,
    ButtonSize::Title,
    ButtonSize::TitleLabelled,
];

const OUTLINES: [Outline; 5] = [
    Outline::Agent,
    Outline::Green,
    Outline::Amber,
    Outline::Red,
    Outline::Purple,
];

const BADGES: [BadgeVariant; 7] = [
    BadgeVariant::Default,
    BadgeVariant::Chip,
    BadgeVariant::Ok,
    BadgeVariant::Warn,
    BadgeVariant::Error,
    BadgeVariant::Info,
    BadgeVariant::Count,
];

const HUES: [Option<Hue>; 12] = [
    None,
    Some(Hue::Red),
    Some(Hue::Teal),
    Some(Hue::Amber),
    Some(Hue::Violet),
    Some(Hue::Blue),
    Some(Hue::Orange),
    Some(Hue::Magenta),
    Some(Hue::Green),
    Some(Hue::Lime),
    Some(Hue::Sky),
    Some(Hue::Grey),
];

const TONES: [Tone; 6] = [
    Tone::Ok,
    Tone::Warn,
    Tone::Error,
    Tone::Info,
    Tone::Muted,
    Tone::StateOn,
];

fn buttons() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_5))
        .child(section(
            "action_button: variants",
            VARIANTS
                .iter()
                .map(|variant| {
                    action_button(format!("button-{}", variant.name()))
                        .variant(*variant)
                        .size(ButtonSize::KiraLg)
                        .label(variant.name())
                        .into_any_element()
                })
                .collect(),
        ))
        .child(section(
            "picker_trigger",
            vec![
                picker_trigger("button-picker", div().child(text("No environment")))
                    .into_any_element(),
            ],
        ))
        .child(section(
            "action_button: sizes",
            SIZES
                .iter()
                .map(|size| {
                    action_button(format!("button-size-{}", size.name()))
                        .variant(ButtonVariant::Dialog)
                        .size(*size)
                        .label(size.name())
                        .into_any_element()
                })
                .collect(),
        ))
        .child(section(
            "action_button: states",
            vec![
                action_button("button-icon")
                    .icon("add")
                    .label("With icon")
                    .into_any_element(),
                action_button("button-icon-only")
                    .icon("close")
                    .size(ButtonSize::KiraIcon)
                    .label("Close")
                    .into_any_element(),
                action_button("button-disabled")
                    .variant(ButtonVariant::Dialog)
                    .label("Disabled")
                    .disabled(true)
                    .into_any_element(),
                action_button("button-pending")
                    .variant(ButtonVariant::DialogPrimary)
                    .label("Saving")
                    .pending(true)
                    .into_any_element(),
                action_button("button-pressed")
                    .label("Pressed")
                    .pressed(true)
                    .into_any_element(),
                action_button("button-shortcut")
                    .variant(ButtonVariant::Dialog)
                    .label("Save")
                    .shortcut("Cmd+S")
                    .into_any_element(),
                action_button("button-tone")
                    .tone(Tone::Error)
                    .label("Error tone")
                    .into_any_element(),
                icon_button("button-icon-bare", "edit", "Edit").into_any_element(),
                split_button(
                    action_button("button-split").icon("add").label("Split"),
                    "button-split-menu",
                    "More",
                    |_, _| {},
                )
                .into_any_element(),
            ],
        ))
        .child(section(
            "action_button: outline tones",
            OUTLINES
                .iter()
                .flat_map(|outline| {
                    [ButtonVariant::Dialog, ButtonVariant::Toolbar].map(|variant| {
                        action_button(format!(
                            "button-outline-{}-{}",
                            variant.name(),
                            outline.name()
                        ))
                        .variant(variant)
                        .outline(*outline)
                        .label(outline.name())
                        .into_any_element()
                    })
                })
                .collect(),
        ))
}

fn marks() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_5))
        .child(section(
            "badge",
            BADGES
                .iter()
                .map(|variant| {
                    badge(format!("badge-{}", variant.name()))
                        .variant(*variant)
                        .label(if *variant == BadgeVariant::Count {
                            "12"
                        } else {
                            variant.name()
                        })
                        .into_any_element()
                })
                .chain([
                    badge("badge-icon")
                        .icon("check")
                        .label("With icon")
                        .into_any_element(),
                    badge("badge-data")
                        .data_font(true)
                        .label("v0.4.6")
                        .into_any_element(),
                ])
                .collect(),
        ))
        .child(section(
            "branch_chip, path_chip, value_chip, named_value_chip",
            vec![
                branch_chip("chapter/v0.4.6", ChipVariant::Default).into_any_element(),
                branch_chip("main", ChipVariant::Info).into_any_element(),
                path_chip("/Users/dev/kira-space", ChipVariant::Warn).into_any_element(),
                value_chip("path", "folder", "", ChipVariant::Default).into_any_element(),
                named_value_chip(
                    "gallery-base-chip",
                    "base",
                    "git-branch",
                    "main",
                    BadgeVariant::Info,
                )
                .into_any_element(),
            ],
        ))
        .child(section(
            "colour_chip",
            HUES.iter()
                .map(|hue| colour_chip(*hue, hue.map_or("none", Hue::name)).into_any_element())
                .collect(),
        ))
        .child(section(
            "colour_dot",
            vec![
                colour_dot(12.0, Some(colours::PROGRESS_FILL)).into_any_element(),
                colour_dot(12.0, None).into_any_element(),
            ],
        ))
        .child(section(
            "swatch",
            vec![
                swatch(
                    "gallery-swatch",
                    Some(colours::PROGRESS_FILL),
                    true,
                    "Chosen",
                    |_, _| {},
                )
                .into_any_element(),
                swatch("gallery-swatch-none", None, false, "None", |_, _| {}).into_any_element(),
            ],
        ))
        .child(section(
            "clipped_inked, muted_of, medium_of, note_of, remark, quoted, status_letter",
            vec![
                clipped_inked(colours::WARN, "changed-name.rs").into_any_element(),
                muted_of(mark("gallery-muted-of", text("muted"))).into_any_element(),
                medium_of(mark("gallery-medium-of", text("medium"))).into_any_element(),
                note_of(Tone::Info, mark("gallery-note-of", text("running"))).into_any_element(),
                remark(Tone::Warn, "The line moved.").into_any_element(),
                quoted("A reply.").into_any_element(),
                status_letter("M", colours::WARN).into_any_element(),
            ],
        ))
        .child(section(
            "status_dot",
            TONES
                .iter()
                .map(|tone| status_dot(*tone, false, None).into_any_element())
                .chain([
                    status_dot(Tone::Warn, true, None).into_any_element(),
                    status_dot(Tone::Ok, false, Some(SharedString::from("Running")))
                        .into_any_element(),
                ])
                .collect(),
        ))
        .child(section(
            "kbd",
            vec![
                kbd("Cmd+K").into_any_element(),
                kbd("Esc").into_any_element(),
            ],
        ))
        .child(section(
            "spinner",
            vec![
                spinner(12.0, SpinnerIcon::Loading, None).into_any_element(),
                spinner(13.0, SpinnerIcon::Sync, Some("Syncing".into())).into_any_element(),
            ],
        ))
        .child(section(
            "progress",
            [0.0, 35.0, 100.0]
                .iter()
                .map(|value| {
                    div()
                        .w(px(160.0))
                        .child(progress(*value))
                        .into_any_element()
                })
                .collect(),
        ))
        .child(section(
            "meter",
            vec![
                div()
                    .wide(Width::W40)
                    .child(meter(px(USAGE_BAR_H), [(0.35, colours::INFO)]))
                    .into_any_element(),
                div()
                    .wide(Width::W40)
                    .child(meter(
                        px(SHARE_BAR_H),
                        [(0.5, colours::OK), (0.25, colours::WARN)],
                    ))
                    .into_any_element(),
            ],
        ))
        .child(section(
            "progress_toned",
            [Tone::Ok, Tone::Error]
                .iter()
                .map(|tone| {
                    div()
                        .w(px(160.0))
                        .child(progress_toned(60.0, Some(*tone)))
                        .into_any_element()
                })
                .collect(),
        ))
        .child(section(
            "script_progress",
            [
                ScriptState::Running,
                ScriptState::Ready,
                ScriptState::Failed,
            ]
            .iter()
            .map(|state| {
                div()
                    .w(px(240.0))
                    .child(
                        script_progress(*state, "Prepare worktree", "Running")
                            .elapsed("4 s")
                            .note("Exit code 1"),
                    )
                    .into_any_element()
            })
            .collect(),
        ))
        .child(section(
            "skeleton",
            vec![
                skeleton(px(160.0), px(12.0)).into_any_element(),
                skeleton(px(40.0), px(40.0)).into_any_element(),
            ],
        ))
}

impl Render for ControlsGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let value_focus = focus_for(&SharedString::from("gallery-value"), window, cx);
        // Two columns keep every widget inside the window, as the web page is.
        let column = || {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(lengths::S_6))
        };
        super::page()
            .items_start()
            .child(column().child(buttons()).child(marks()).child(section(
                "clamped",
                vec![
                    clamped(
                        "gallery-clamped",
                        "gallery-clamped",
                        32.0,
                        false,
                        ("Show more".into(), "Show less".into()),
                        text("One\nTwo\nThree\nFour"),
                        |_, _| {},
                    )
                    .into_any_element(),
                ],
            )))
            .child(
                column()
                    .child(section(
                        "card",
                        [CardVariant::Inset, CardVariant::Section, CardVariant::List]
                            .iter()
                            .map(|variant| {
                                div()
                                    .w(px(180.0))
                                    .child(card(*variant).child(text(variant.name())))
                                    .into_any_element()
                            })
                            .collect(),
                    ))
                    .child(section(
                        "detail_section",
                        vec![
                            div()
                                .w(px(260.0))
                                .child(detail_section(
                                    Some("gallery-detail-section"),
                                    "Section",
                                    None,
                                    text("Body"),
                                ))
                                .into_any_element(),
                            flush_detail_section(
                                Some("gallery-flush-detail"),
                                "Flush",
                                None,
                                text("Body"),
                            ),
                        ],
                    ))
                    .child(section(
                        "alert",
                        [AlertVariant::Error, AlertVariant::Warn, AlertVariant::Info]
                            .iter()
                            .map(|variant| {
                                div()
                                    .w(px(260.0))
                                    .child(
                                        alert(*variant)
                                            .child(text(format!("{} alert", variant.name()))),
                                    )
                                    .into_any_element()
                            })
                            .chain([div()
                                .w(px(260.0))
                                .child(
                                    alert(AlertVariant::Info)
                                        .no_icon()
                                        .strip(true)
                                        .child(text("Banner strip")),
                                )
                                .into_any_element()])
                            .collect(),
                    ))
                    .child(section(
                        "error_alert",
                        vec![
                            div()
                                .flex()
                                .flex_col()
                                .w(Width::W80.px())
                                .children(error_alert("gallery-error", Some("Could not read")))
                                .children(
                                    error_alert("gallery-error-strip", Some("Banner")).strip(),
                                )
                                .children(error_alert("gallery-error-absent", None::<&str>))
                                .into_any_element(),
                        ],
                    ))
                    .child(section(
                        "save_error",
                        vec![
                            div()
                                .w(px(420.0))
                                .child(save_error("gallery-save", "Could not write the file."))
                                .into_any_element(),
                            div()
                                .w(px(420.0))
                                .child(
                                    save_error("gallery-conflict", "The file changed on disk.")
                                        .variant(AlertVariant::Warn)
                                        .conflict("Refresh", |_, _| {}, "Overwrite", |_, _| {}),
                                )
                                .into_any_element(),
                        ],
                    ))
                    .child(section(
                        "empty_state",
                        vec![
                            div()
                                .w(px(240.0))
                                .child(
                                    empty_state("No tasks yet")
                                        .icon("list-tree")
                                        .description("Create one to start.")
                                        .child(
                                            action_button("empty-action")
                                                .variant(ButtonVariant::Dialog)
                                                .label("New task"),
                                        ),
                                )
                                .into_any_element(),
                            div()
                                .w(px(240.0))
                                .child(empty_state("Loading").loading(true))
                                .into_any_element(),
                        ],
                    ))
                    .child(section(
                        "inline_state",
                        [InlineKind::Loading, InlineKind::Empty, InlineKind::Error]
                            .iter()
                            .map(|kind| {
                                inline_state(*kind)
                                    .child(text(kind.name()))
                                    .into_any_element()
                            })
                            .collect(),
                    ))
                    .child(section(
                        "disclosure",
                        vec![
                            div()
                                .w(px(220.0))
                                .child(
                                    disclosure("gallery-disclosure")
                                        .label("Details")
                                        .open(self.open)
                                        .on_toggle(move |open, _, cx| {
                                            entity.update(cx, |this, cx| {
                                                this.open = open;
                                                cx.notify();
                                            });
                                        })
                                        .child(mark(
                                            "gallery-disclosure-body",
                                            text("Hidden until opened"),
                                        )),
                                )
                                .into_any_element(),
                            div()
                                .w(px(220.0))
                                .child(
                                    disclosure("gallery-disclosure-meta")
                                        .label("Meta")
                                        .meta(true),
                                )
                                .into_any_element(),
                        ],
                    ))
                    .child(section(
                        "key_value_list",
                        vec![
                            key_value_list(
                                KeyValueDensity::Default,
                                KeyValueColumns::Auto,
                                [("Name", "kira"), ("Branch", "main")],
                            )
                            .into_any_element(),
                            key_value_list(
                                KeyValueDensity::Compact,
                                KeyValueColumns::Fixed,
                                [("Name", "kira"), ("Branch", "main")],
                            )
                            .into_any_element(),
                            key_value_list(
                                KeyValueDensity::Approval,
                                KeyValueColumns::Approval,
                                [("Command", "git push")],
                            )
                            .into_any_element(),
                        ],
                    ))
                    .child(section("badge: tip, remove, tone", extra_badges()))
                    .child(section("card: plain, selected, toned", extra_cards()))
                    .child(section(
                        "table",
                        vec![
                            sample_table(),
                            sample_lines(),
                            compact_table(),
                            ruled_table(),
                            head_row(),
                        ],
                    ))
                    .child(section(
                        "module_start",
                        vec![
                            module_start("Docker")
                                .icon("server")
                                .description("No engine yet.")
                                .into_any_element(),
                        ],
                    ))
                    .child(section(
                        "key_value_row, code_block",
                        vec![
                            key_value_row(KeyValueColumns::Approval, "Command", text("git push"))
                                .density(KeyValueDensity::Approval)
                                .testid("gallery-kv-row")
                                .into_any_element(),
                            code_block("gallery-code", "kubectl get pods\n  -n default")
                                .into_any_element(),
                        ],
                    ))
                    .child(section("query_view", query_states()))
                    .child(section("States", states(self.last, window, cx)))
                    .child(section("shaped_dot, sparkline, app_icon", shapes()))
                    .child(section("quiet words", quiet_words(&value_focus)))
                    .child(section("row errors", row_errors())),
            )
    }
}

/// One control of every face kind at rest, chosen and disabled. A spec adds hover and focus.
fn states(
    last: Option<&'static str>,
    window: &mut Window,
    cx: &mut Context<ControlsGallery>,
) -> Vec<AnyElement> {
    const KINDS: [(FaceKind, &str); 6] = [
        (FaceKind::Control, "control"),
        (FaceKind::Row, "row"),
        (FaceKind::Cell, "cell"),
        (FaceKind::Tab, "tab"),
        (FaceKind::Link, "link"),
        (FaceKind::Text, "text"),
    ];
    const IDS: [[&str; 3]; 6] = [
        ["control-rest", "control-selected", "control-disabled"],
        ["row-rest", "row-selected", "row-disabled"],
        ["cell-rest", "cell-selected", "cell-disabled"],
        ["tab-rest", "tab-selected", "tab-disabled"],
        ["link-rest", "link-selected", "link-disabled"],
        ["text-rest", "text-selected", "text-disabled"],
    ];
    let view = cx.entity();
    let mut cells = Vec::new();
    for ((kind, name), ids) in KINDS.into_iter().zip(IDS) {
        for (at, id) in ids.into_iter().enumerate() {
            let testid = format!("gallery-state-{id}");
            let focus = focus_for(&testid.clone().into(), window, cx);
            let face = Face::new(kind).selected(at == 1).disabled(at == 2);
            let held = view.clone();
            let pick: Press = Rc::new(move |_, cx| {
                held.update(cx, |page, cx| {
                    page.last = Some(id);
                    cx.notify();
                });
            });
            let pick = (at != 2).then_some(pick);
            let cell = press(testid.clone(), &focus, face, pick)
                .px(px(lengths::S_3))
                .py(px(lengths::S_1))
                .child(text(format!("{name} {at}")));
            let mut marked = mark(testid, cell).focus(&focus);
            if at == 2 {
                marked = marked.alpha(DISABLED_ALPHA);
            }
            cells.push(marked.into_any_element());
        }
    }
    let shown = last.unwrap_or("none");
    cells.push(mark("gallery-state-last", text(shown)).into_any_element());
    cells
}

fn shapes() -> Vec<AnyElement> {
    let dots = [DotShape::Filled, DotShape::Ring, DotShape::Square]
        .into_iter()
        .map(|shape| shaped_dot(Tone::Info, shape, false, None).into_any_element());
    let line = sparkline(
        vec![1.0, 4.0, 2.0, 6.0, 3.0],
        None,
        colours::INFO.hsla(),
        row_height(),
    );
    let icon = Image::from_bytes(ImageFormat::Svg, APP_ICON_SVG.to_vec());
    dots.chain([
        div().wide(Width::W40).child(line).into_any_element(),
        app_icon(Arc::new(icon)).into_any_element(),
    ])
    .collect()
}

/// Stands in for the app's icon, which the shell holds.
const APP_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#2d9cdb"/></svg>"##;

fn quiet_words(focus: &FocusHandle) -> Vec<AnyElement> {
    let press: Press = Rc::new(|_, _| {});
    vec![
        div()
            .flex()
            .wide(Width::W40)
            .child(value_button("gallery-value", focus, "8080", false, press))
            .into_any_element(),
        clipped_medium("Leading title").into_any_element(),
        glyph_line_sm("folder", text("Small glyph line"), colours::FG_MUTED).into_any_element(),
        muted_xs_of(text("2 min ago")).into_any_element(),
        muted_sm_of(text("3 sessions")).into_any_element(),
        ui_of(text("UI font")).into_any_element(),
        toned_of(Tone::Warn, text("Drawn in a tone")).into_any_element(),
        inked_of(colours::INFO, text("Drawn in a colour")).into_any_element(),
        sized_of(TextSize::Sm, text("Drawn a step down")).into_any_element(),
        unbroken("One line that the box around it clips").into_any_element(),
        subtle("Subtle words").into_any_element(),
        muted_label("Muted name").into_any_element(),
        muted_label_noted("Muted name", "with an aside").into_any_element(),
        div()
            .wide(Width::W40)
            .child(path_line("/home/dev/projects/orders-service"))
            .into_any_element(),
    ]
}

fn row_errors() -> Vec<AnyElement> {
    let line = |body: AnyElement| div().flex().wide(Width::W60).child(body).into_any_element();
    vec![
        line(
            error_chip(
                "gallery-error-chip",
                "gallery-error-chip",
                "Show the error",
                "Connection refused",
                |_, _, _| {},
            )
            .into_any_element(),
        ),
        line(row_error("gallery-row-error", "Connection refused").into_any_element()),
        line(full_error("dial tcp 127.0.0.1:5432: connection refused").into_any_element()),
        line(
            error_alert_around("gallery-error-around", text("Could not connect"))
                .into_any_element(),
        ),
    ]
}

fn query_states() -> Vec<AnyElement> {
    let labels = || QueryLabels {
        loading: "Loading…".into(),
        failed: "Couldn’t load".into(),
        retry: "Retry".into(),
    };
    let retry: Press = Rc::new(|_, _| {});
    let pane = QueryState::Failed {
        message: "No engine yet.".into(),
        retry: Some(retry),
    };
    let empty = QueryState::Empty {
        glyph: "inbox",
        title: "No rows".into(),
        hint: None,
        testid: "gallery-query-empty",
    };
    vec![
        query_view(QueryVariant::Inline, QueryState::Loading, labels()).element(),
        query_view(QueryVariant::Inline, empty, labels()).element(),
        query_view(QueryVariant::Pane, pane, labels())
            .error_testid("gallery-query-error")
            .element(),
    ]
}

fn extra_badges() -> Vec<AnyElement> {
    vec![
        badge("badge-tip")
            .variant(Tone::Ok.into())
            .label("200 OK")
            .tip("The request succeeded")
            .into_any_element(),
        chip(None, colours::FG_MUTED.hsla(), Some(colours::BORDER.hsla()))
            .child(text("outlined"))
            .into_any_element(),
        badge("badge-removable")
            .label("status:open")
            .removable("Remove filter", |_, _| {})
            .into_any_element(),
    ]
}

fn extra_cards() -> Vec<AnyElement> {
    [
        card(CardVariant::Plain).testid("card-plain"),
        card(CardVariant::Plain)
            .testid("card-selected")
            .selected(true),
        card(CardVariant::Plain)
            .testid("card-toned")
            .tone(Tone::Warn),
    ]
    .into_iter()
    .map(|card| card.child(text("Card")).into_any_element())
    .collect()
}

/// The head and one row a virtual list would draw.
fn sample_lines() -> AnyElement {
    let column = |title| table_column(title).width(ColumnWidth::Fixed(Width::W24.px()));
    let columns = || [column("Name"), column("Size").align_end()];
    let line = table_line(
        "gallery-table-line",
        columns(),
        [Cell::text("web-1"), Cell::data("12 MB")],
        false,
    );
    div()
        .flex()
        .flex_col()
        .w_full()
        .child(table_head(columns()))
        .child(div().tall(Height::Row).child(line))
        .into_any_element()
}

fn head_row() -> AnyElement {
    column_heads()
        .child(text("Column heads of a list"))
        .into_any_element()
}

fn compact_table() -> AnyElement {
    table(
        "gallery-table-compact",
        [
            table_column("").width(ColumnWidth::Content),
            table_column("CPU").width(ColumnWidth::Content).align_end(),
        ],
    )
    .compact()
    .rows([table_row([
        Cell::text("Total"),
        Cell::text("3%").attr("col", "cpu"),
    ])])
    .into_any_element()
}

fn ruled_table() -> AnyElement {
    table(
        "gallery-table-ruled",
        [
            table_column("").width(ColumnWidth::Content).gutter(),
            table_column("id"),
        ],
    )
    .dividers()
    .ruled()
    .row_height(Height::Control.px())
    .rows([table_row([Cell::data("1"), Cell::data("c1d0-88ae")])])
    .into_any_element()
}

fn sample_table() -> AnyElement {
    let rows = [("main", "2 ahead"), ("chapter/v0.4.6", "clean")];
    table(
        "gallery-table",
        [
            table_column("Branch").width(ColumnWidth::Content),
            table_column("State"),
        ],
    )
    .dividers()
    .rows(
        rows.into_iter()
            .enumerate()
            .map(|(index, (branch, state))| {
                table_row([Cell::data(branch), Cell::text(state)]).selected(index == 1)
            }),
    )
    .into_any_element()
}
