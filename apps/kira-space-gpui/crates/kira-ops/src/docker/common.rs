//! Parts several Docker views draw: origin glyph, meters, the engine chip, on-demand
//! measurements and the focus of list rows.

use gpui_component::v_flex;
use kira_ui::controls::error_alert;
use kira_ui::controls::medium_of;
use kira_ui::controls::meter;
use kira_ui::controls::muted;
use kira_ui::controls::muted_sm;
use kira_ui::controls::muted_xs_of;
use kira_ui::controls::sized;
use kira_ui::controls::tool_button;
use kira_ui::layout::{column, row};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::DETAIL_COLUMN_MIN;
use kira_ui::scale::HAIRLINE;
use kira_ui::scale::IconSize;
use kira_ui::scale::SKELETON_LINE_H;
use kira_ui::scale::SKELETON_LINE_W;
use kira_ui::scale::SKELETON_TITLE_H;
use kira_ui::scale::SKELETON_TITLE_W;
use kira_ui::scale::SPARK_AREA_ALPHA;
use kira_ui::scale::Space;
use kira_ui::scale::USAGE_BAR_H;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, PathBuilder, Pixels, Point, SharedString, Styled as _, Window, canvas, div,
    point, px,
};
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_core::view::relative::RelativeTime;
use kira_core::view::tree_panel;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    ButtonVariant, InlineKind, Tone, action_button, detail_section, inline_state, skeleton,
    status_dot,
};
use kira_ui::list::ListHandle;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip, tooltip_card};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{faded, icon};
use kira_wire::docker::{Container, Status};

use super::store::Docker;

/// A tooltip builder for a plain element.
pub(super) fn tip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    tooltip(text, None)
}

/// The height of a two-line row, by the Appearance setting.
pub(super) fn row_height(cx: &App) -> Pixels {
    tree_panel::density(cx).double_row_height()
}

pub(super) fn group_key(project: &str) -> String {
    format!("g:{project}")
}

/// What a container's row needs besides the container.
pub(super) struct RowCtl<'a> {
    pub busy: bool,
    pub focus: &'a FocusHandle,
    pub store: &'a Entity<Docker>,
}

/// A container's name, standing back once it no longer runs.
pub(super) fn name_words(container: &Container, running: bool) -> Div {
    if running {
        div().child(text(container.name.clone()))
    } else {
        muted(container.name.clone())
    }
}

/// Milliseconds of an RFC 3339 instant.
pub(super) fn instant_ms(value: &str, cx: &App) -> Option<i64> {
    // Typed by the clock's own value: this crate names no time library.
    fn parse_like<T: std::str::FromStr>(_: &T, value: &str) -> Option<T> {
        value.parse().ok()
    }
    parse_like(&Clock::now(cx), value).map(|at| at.as_millisecond())
}

pub(super) fn date_time(at_ms: i64, cx: &App) -> Option<String> {
    kira_i18n::format::date_time(Clock::locale(cx), at_ms, &Clock::zone(cx))
}

pub(super) fn origin_tooltip(container: &Container, cx: &App) -> String {
    let name = container.origin_name.as_str();
    let named = |message, tool: &str, cx: &App| {
        t(cx, message, &[("tool", tool.into()), ("name", name.into())])
    };
    match container.origin.as_str() {
        "compose" => t(
            cx,
            docker::ORIGIN_COMPOSE_TOOLTIP,
            &[("tool", "Compose".into())],
        ),
        "devcontainer" if !name.is_empty() => t(
            cx,
            docker::ORIGIN_DEVCONTAINER_NAMED_TOOLTIP,
            &[("name", name.into())],
        ),
        "devcontainer" => t(cx, docker::ORIGIN_DEVCONTAINER_TOOLTIP, &[]),
        "testcontainers" => "Testcontainers".to_owned(),
        "kind" => t(cx, docker::ORIGIN_KIND_TOOLTIP, &[("name", name.into())]),
        "kubernetes" => named(docker::ORIGIN_KUBERNETES_TOOLTIP, "Kubernetes", cx),
        "swarm" => named(docker::ORIGIN_SWARM_TOOLTIP, "Swarm", cx),
        "buildx" => named(docker::ORIGIN_BUILDX_TOOLTIP, "Buildx", cx),
        other => other.to_owned(),
    }
}

/// The tool that made a container, as a glyph naming it on hover.
pub(super) fn origin_icon(testid: &'static str, container: &Container, cx: &App) -> AnyElement {
    let (glyph, colour) = match container.origin.as_str() {
        "compose" => ("layers", colours::INFO),
        "kubernetes" | "kind" => ("server-process", colours::INFO),
        "swarm" => ("type-hierarchy", colours::INFO),
        "buildx" => ("tools", colours::FG_MUTED),
        "devcontainer" => ("remote-explorer", colours::HUE_TEAL),
        _ => ("beaker", colours::HUE_TEAL),
    };
    let el = div()
        .id(SharedString::from(format!("origin-{}", container.id)))
        .flex_none()
        .delayed_tooltip(tip(origin_tooltip(container, cx)))
        .child(icon(glyph).sized(IconSize::Sm).ink(colour.hsla()));
    mark(testid, el)
        .data("origin", container.origin.clone())
        .into_any_element()
}

/// The fill of a meter: calm until it nears the limit.
fn usage_colour(percent: f64) -> Colour {
    if percent >= 90.0 {
        colours::ERROR
    } else if percent >= 70.0 {
        colours::WARN
    } else {
        colours::INFO
    }
}

pub(super) fn usage_bar(percent: f64) -> AnyElement {
    let shown = percent.clamp(0.0, 100.0);
    let track = meter(
        px(USAGE_BAR_H),
        [(shown as f32 / 100.0, usage_colour(shown))],
    );
    mark("docker-usage-bar", track).into_any_element()
}

/// The last samples as a filled line against `top`, or against the highest of them without one.
pub(super) fn sparkline(
    values: Vec<f64>,
    top: Option<f64>,
    colour: Hsla,
    height: Pixels,
) -> AnyElement {
    let top = top
        .filter(|t| *t > 0.0)
        .unwrap_or_else(|| values.iter().copied().fold(1.0_f64, f64::max));
    let area = div()
        .absolute()
        .size_full()
        .child(trace(values.clone(), top, colour, Trace::Area));
    div()
        .relative()
        .w_full()
        .h(height)
        .radius_sm()
        .bg(colours::BG_INPUT.hsla())
        .child(faded(area, SPARK_AREA_ALPHA))
        .child(trace(values, top, colour, Trace::Line))
        .into_any_element()
}

#[derive(Clone, Copy)]
enum Trace {
    Area,
    Line,
}

fn trace(values: Vec<f64>, top: f64, colour: Hsla, kind: Trace) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if values.len() < 2 {
                return;
            }
            let step = bounds.size.width / (values.len() - 1) as f32;
            let at = |i: usize| {
                let level = (values[i] / top).clamp(0.0, 1.0) as f32;
                point(
                    bounds.origin.x + step * i as f32,
                    bounds.origin.y + bounds.size.height * (1.0 - level),
                )
            };
            let mut path = match kind {
                Trace::Area => {
                    let mut area = PathBuilder::fill();
                    area.move_to(point(bounds.origin.x, bounds.bottom()));
                    area.line_to(at(0));
                    area
                }
                Trace::Line => {
                    let mut line = PathBuilder::stroke(px(HAIRLINE));
                    line.move_to(at(0));
                    line
                }
            };
            for i in 1..values.len() {
                path.line_to(at(i));
            }
            if matches!(kind, Trace::Area) {
                path.line_to(point(bounds.right(), bounds.bottom()));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .size_full()
}

fn engine_tone(status: Option<&Status>) -> (Tone, &'static str) {
    match status.map(|s| (s.state.as_str(), s.reason.as_str())) {
        None => (Tone::Muted, "loading"),
        Some(("ok", _)) => (Tone::Ok, "ok"),
        Some((_, "permission-denied" | "tls")) => (Tone::Warn, "unavailable"),
        Some(_) => (Tone::Error, "unavailable"),
    }
}

/// The engine in use; its menu picks another context.
pub(super) fn endpoint_chip(store: &Entity<Docker>, cx: &App) -> AnyElement {
    let docker_store = store.read(cx);
    let status = docker_store.status(cx);
    let (tone, state) = engine_tone(status);
    let context = status
        .map(|s| s.endpoint.context.clone())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "docker".to_owned());
    let insecure = status.is_some_and(|s| !s.endpoint.host.is_empty() && !s.endpoint.secure);
    let automatic = status.is_none_or(|s| s.endpoint.source != "selected");
    let contexts = docker_store.contexts(cx).to_vec();
    let chip_label = t(
        cx,
        docker::ENDPOINT_CHIP_ARIA,
        &[("context", context.clone().into())],
    );
    let store = store.clone();
    let anchor: Rc<Cell<Point<Pixels>>> = Rc::default();
    let below = anchor.clone();
    let chip = action_button("docker-endpoint-chip")
        .variant(ButtonVariant::Field)
        .name(chip_label)
        .content(
            row(Space::S3)
                .medium()
                .child(
                    mark(
                        "docker-status-dot",
                        div().child(status_dot(tone, false, None)),
                    )
                    .data("engine", state),
                )
                .child(text(context.clone()))
                .child(
                    icon("chevron-down")
                        .sized(IconSize::Xs)
                        .ink(colours::FG_MUTED.hsla()),
                ),
        )
        .on_press(move |window, cx| {
            let at = anchor.get();
            let entry = |id: &str, label: String, detail: Option<String>, testid: &str| Entry {
                id: id.to_owned().into(),
                test_id: Some(testid.to_owned().into()),
                label: label.into(),
                detail: detail.map(Into::into),
                ..Entry::default()
            };
            let window_id = window.window_handle().window_id();
            let pick = |name: String| {
                let store = store.clone();
                Rc::new(move |cx: &mut App| {
                    let name = name.clone();
                    store.update(cx, |s, cx| s.use_context(name, window_id, cx));
                })
            };
            let mut rows = vec![
                RadioRow::Option(Box::new(RadioOption {
                    entry: entry(
                        "docker-context-automatic",
                        t(cx, docker::ENDPOINT_AUTOMATIC_OPTION, &[]),
                        None,
                        "docker-context-automatic",
                    ),
                    value: Some("".into()),
                    rerun: false,
                    run: pick(String::new()),
                })),
                RadioRow::Separator,
            ];
            rows.extend(contexts.iter().map(|c| {
                RadioRow::Option(Box::new(RadioOption {
                    entry: entry(
                        &format!("docker-context-{}", c.name),
                        c.name.clone(),
                        Some(c.host.clone()),
                        "docker-context-option",
                    ),
                    value: Some(c.name.clone().into()),
                    rerun: false,
                    run: pick(c.name.clone()),
                }))
            }));
            let value = if automatic {
                String::new()
            } else {
                context.clone()
            };
            let menu = MenuItem::Radio {
                id: "docker-context".into(),
                value: Some(value.into()),
                items: rows,
            };
            open_menu(window, at, vec![menu], cx);
        });
    row(Space::S2)
        .child(
            div().relative().child(chip).child(
                canvas(
                    move |bounds, _, _| below.set(bounds.bottom_left()),
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            ),
        )
        .when(insecure, |el| {
            el.child(mark(
                "docker-insecure",
                div()
                    .id("docker-insecure")
                    .delayed_tooltip(tip(t(cx, docker::ENDPOINT_INSECURE_TOOLTIP, &[])))
                    .child(
                        icon("warning")
                            .sized(IconSize::Sm)
                            .ink(colours::WARN.hsla()),
                    ),
            ))
        })
        .into_any_element()
}

/// What an on-demand measurement shows.
pub(super) struct Measurement {
    pub(super) testid: &'static str,
    pub(super) title: String,
    pub(super) not_measured: String,
    pub(super) taken_at: Option<String>,
    pub(super) measuring: bool,
    pub(super) error: Option<String>,
    pub(super) body: Option<AnyElement>,
}

pub(super) type Measure = Rc<dyn Fn(&mut Window, &mut App)>;

pub(super) fn measured_section(
    section: Measurement,
    measure: Measure,
    tooltip_text: String,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = section.testid;
    let taken = section
        .taken_at
        .as_deref()
        .and_then(|at| instant_ms(at, cx));
    let age = taken.map(|at| {
        window.use_keyed_state(SharedString::from(format!("{id}-age-{at}")), cx, |_, cx| {
            RelativeTime::new(at, cx)
        })
    });
    let has_data = section.body.is_some();
    let mut actions = row(Space::S2);
    if let Some(age) = age {
        actions = actions.child(mark(format!("{id}-taken"), muted_xs_of(age)));
    }
    let refresh = measure.clone();
    actions = actions.child(
        tool_button(format!("{id}-refresh"), "refresh", tooltip_text.clone())
            .pending(section.measuring)
            .on_press(move |window, cx| refresh(window, cx)),
    );
    let mut out = column(Space::S4);
    if let Some(error) = section.error {
        let testid = format!("{id}-error");
        if has_data {
            out = out.children(error_alert(testid, Some(error)));
        } else {
            let line = inline_state(InlineKind::Error).child(text(error));
            out = out.child(mark(testid, div().child(line)).data("slot", "inline-state"));
        }
    }
    if let Some(body) = section.body {
        out = out.child(body);
    } else if section.measuring {
        out = out.child(mark(
            format!("{id}-measuring"),
            inline_state(InlineKind::Loading).child(text(t(cx, docker::MEASURING_LOADING, &[]))),
        ));
    } else {
        out = out.child(
            row(Space::S5)
                .child(inline_state(InlineKind::Empty).child(text(section.not_measured)))
                .child(
                    action_button(format!("{id}-measure"))
                        .icon("dashboard")
                        .label(t(cx, docker::MEASURE_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .tooltip(tooltip_card(tooltip_text))
                        .on_press(move |window, cx| measure(window, cx)),
                ),
        );
    }
    let card = titled(section.title, Some(actions.into_any_element()), out);
    mark(id, div().child(card)).into_any_element()
}

/// One focus handle per row of a list, so a row itself holds the keyboard.
#[derive(Clone, Default)]
pub(super) struct RowFocus {
    rows: Rc<RefCell<HashMap<SharedString, FocusHandle>>>,
    entered: Rc<Cell<bool>>,
}

impl RowFocus {
    pub(super) fn handle(&self, key: &str, cx: &mut App) -> FocusHandle {
        self.rows
            .borrow_mut()
            .entry(SharedString::from(key.to_owned()))
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// The handle of a row being drawn; a row that got the keyboard becomes the active one.
    pub(super) fn claim(
        &self,
        key: &str,
        active: bool,
        list: &ListHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> FocusHandle {
        let focus = self.handle(key, cx);
        if focus.is_focused(window) && !active {
            list.set_active(key.to_owned());
            window.on_next_frame(|window, _| window.refresh());
        }
        focus
    }

    /// Moves the keyboard to the row the list made active.
    pub(super) fn follow(&self) -> impl Fn(&str, &mut Window, &mut App) + 'static {
        let rows = self.clone();
        move |key, window, cx| rows.handle(key, cx).focus(window, cx)
    }

    /// Holds the list, noting what reaches it.
    pub(super) fn watch(&self, list: AnyElement) -> AnyElement {
        let (key, pointer) = (self.entered.clone(), self.entered.clone());
        v_flex()
            .size_full()
            .capture_key_down(move |event, _, _| key.set(event.keystroke.key == "enter"))
            .capture_any_mouse_down(move |_, _, _| pointer.set(false))
            .child(list)
            .into_any_element()
    }

    /// Whether Enter, not the pointer, is what reached the list last.
    pub(super) fn entered(&self) -> bool {
        self.entered.get()
    }
}

/// The words for starting, stopping and restarting a container.
pub(super) fn action_label(action: super::store::Action, cx: &App) -> String {
    use super::store::Action;
    let message = match action {
        Action::Start => common::ACTION_START_LABEL,
        Action::Stop => common::ACTION_STOP_LABEL,
        Action::Restart => common::ACTION_RESTART_LABEL,
    };
    t(cx, message, &[])
}

/// A titled block of a detail pane.
pub(super) fn section(title: String, body: impl IntoElement) -> AnyElement {
    titled(title, None, body)
}

fn titled(title: String, actions: Option<AnyElement>, body: impl IntoElement) -> AnyElement {
    detail_section(Some("card"), title, actions, body)
}

/// Two columns while each keeps half the web's 768 px breakpoint, else one.
pub(super) fn two_columns(first: impl IntoElement, second: impl IntoElement) -> gpui::Div {
    let half = || div().flex_1().flex_basis(px(DETAIL_COLUMN_MIN)).min_w_0();
    row(Space::S5)
        .flex_wrap()
        .items_start()
        .child(half().child(first))
        .child(half().child(second))
}

/// The loading bars of a container's pane.
pub(super) fn detail_skeleton() -> gpui::Div {
    column(Space::S3)
        .child(skeleton(px(SKELETON_TITLE_W), px(SKELETON_TITLE_H)))
        .child(skeleton(px(SKELETON_LINE_W), px(SKELETON_LINE_H)))
}

/// A figure and what it counts, on one baseline of `line`.
pub(super) fn figure(
    line: gpui::Div,
    testid: &'static str,
    value: String,
    note: String,
) -> gpui::Div {
    line.items_baseline()
        .child(mark(testid, medium_of(sized(TextSize::Lg, value))))
        .child(muted_sm(note))
}
