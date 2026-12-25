//! What the dialogs and rows know of each engine, and the grid that picks one.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::behaviour::query::Needle;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError};
pub(crate) use kira_studio::connections::{is_aws_kind as is_aws, is_file_kind as is_file};
use kira_ui::forms::{InputSize, search_field};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{Colour, colours, lengths};
use kira_wire::bridge::{FILES_SERVICE_CHOOSE_OPEN, FileFilter, FilesChooseOpenArgs};

pub(crate) struct Engine {
    pub(crate) kind: &'static str,
    pub(crate) label: &'static str,
    pub(crate) port: Option<i64>,
    /// Each engine gets a hue distinct from engines it often sits beside.
    pub(crate) accent: Colour,
}

const fn engine(
    kind: &'static str,
    label: &'static str,
    port: Option<i64>,
    accent: Colour,
) -> Engine {
    Engine {
        kind,
        label,
        port,
        accent,
    }
}

pub(crate) const ENGINES: [Engine; 10] = [
    engine("postgres", "PostgreSQL", Some(5432), colours::CAT_CYAN),
    engine("mariadb", "MariaDB", Some(3306), colours::CAT_BLUE),
    engine("mysql", "MySQL", Some(3306), colours::CAT_TEAL),
    engine("sqlite", "SQLite", None, colours::CAT_VIOLET),
    // The HTTP interface, the only port the client speaks.
    engine("clickhouse", "ClickHouse", Some(8123), colours::CAT_ORANGE),
    engine("mongodb", "MongoDB", Some(27017), colours::CAT_GREEN),
    engine("redis", "Redis", Some(6379), colours::CAT_RED),
    engine("kafka", "Kafka", Some(9092), colours::CAT_AMBER),
    engine("sqs", "SQS", None, colours::CAT_MAGENTA),
    engine("s3", "S3", None, colours::CAT_OLIVE),
];

pub(crate) fn by_kind(kind: &str) -> Option<&'static Engine> {
    ENGINES.iter().find(|e| e.kind == kind)
}

pub(crate) type Pick = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// The searchable engine cards, `selected` checked.
pub(crate) fn engine_grid(
    search: &Entity<InputState>,
    selected: &str,
    pick: &Pick,
    cx: &App,
) -> impl IntoElement {
    let needle = Needle::new(&search.read(cx).value());
    let search_label: SharedString = t(
        cx,
        studio::PROJECT_CONNECTION_DIALOG_ENGINE_SEARCH_PLACEHOLDER,
        &[],
    )
    .into();
    let cards = ENGINES
        .iter()
        .filter(|e| needle.matches(e.label))
        .map(|engine| {
            let checked = engine.kind == selected;
            let kind = engine.kind;
            let pick = pick.clone();
            mark(
                format!("connection-kind-{kind}"),
                div()
                    .id(kind)
                    .role(Role::RadioButton)
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_label(engine.label)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .p(px(lengths::S_3))
                    .border_1()
                    .rounded(px(lengths::S_2))
                    .border_color(if checked {
                        colours::FG.hsla()
                    } else {
                        colours::BORDER.hsla()
                    })
                    .when(checked, |el| el.bg(colours::SELECT.hsla()))
                    .hover(|el| el.bg(colours::BG_INPUT.hsla()))
                    .on_click(move |_, window, cx| pick(kind, window, cx))
                    .child(mark(
                        "kind-icon",
                        div()
                            .size(px(16.0))
                            .text_color(engine.accent.hsla())
                            .child(icon("database").size(16.0)),
                    ))
                    .child(text(engine.label)),
            )
            .data("slot", "radio-group-card")
        });
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .child(
            search_field(
                "connection-engine-search",
                search,
                search_label,
                t(cx, common::ACTION_CLOSE_LABEL, &[]),
            )
            .size(InputSize::KiraLg),
        )
        .child(mark(
            "connection-kind",
            div()
                .id("connection-kind")
                .role(Role::RadioGroup)
                .grid()
                .grid_cols(3)
                .gap(px(lengths::S_2))
                .children(cards),
        ))
}

/// The open-file dialog's question for a SQLite database.
fn sqlite_picker(cx: &App) -> FilesChooseOpenArgs {
    let filter = |name: String, extensions: &[&str]| FileFilter {
        name,
        extensions: extensions.iter().map(|&e| e.to_owned()).collect(),
    };
    FilesChooseOpenArgs {
        filters: vec![
            filter(
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_SQLITE_FILTER_LABEL,
                    &[],
                ),
                &["sqlite", "sqlite3", "db", "db3"],
            ),
            filter(t(cx, studio::COMMON_ALL_FILES_LABEL, &[]), &["*"]),
        ],
        title: t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_DATABASE_PICKER_TITLE,
            &[],
        ),
    }
}

/// A SQLite file path with its Browse button.
pub(crate) fn database_row(path: impl IntoElement, browse: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(lengths::S_1))
        .child(div().flex_1().min_w_0().child(path))
        .child(browse)
}

/// Asks for a SQLite file; `done` gets its path, or why the question failed. A cancel says nothing.
pub(crate) fn choose_sqlite<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Result<String, CallError>, &mut Window, &mut Context<V>) + 'static,
) {
    let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (sqlite_picker(cx),), cx);
    cx.spawn_in(window, async move |this, cx| {
        let chosen = match call.wait().await {
            Ok(chosen) => match chosen.file.filter(|_| !chosen.canceled) {
                Some(file) => Ok(file.path),
                None => return,
            },
            Err(error) => Err(error),
        };
        this.update_in(cx, |this, window, cx| done(this, chosen, window, cx))
            .ok();
    })
    .detach();
}
