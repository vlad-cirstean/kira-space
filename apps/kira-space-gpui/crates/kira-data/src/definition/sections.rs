//! The Structure pane: properties, columns, indexes, constraints and validation.

use std::rc::Rc;

use gpui::FocusHandle;
use gpui::prelude::*;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, Pixels, Point, SharedString, Stateful, Window, div, px,
};
use kira_core::announce::announce;
use kira_core::behaviour::query::matches_query;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::tabs::OpenTab;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::definition::{self, ConstraintRow};
use kira_studio::glossary::column_type_icon;
use kira_studio::path;
use kira_studio::tab_requests::{self, TabRequest};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::code_block;
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, InlineKind, action_button, badge, inline_state,
};
use kira_ui::controls::{MenuAt, Press, RowMenu as _, pressable};
use kira_ui::list::{ListRow, roving};
use kira_ui::mark::Mark;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::scale::HAIRLINE;
use kira_ui::style::FocusRing as _;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{Height, Space, Width};
use kira_ui::{column, row};
use kira_ui::{icon, mark, text};
use kira_wire::Json;
use kira_wire::model::{ColumnMeta, DefinitionSection, IndexMeta};

use super::{DefinitionView, Loaded};
use crate::view::{say, say_with, type_text};
use kira_core::view::tree_panel::row_height;

const ICON_W: f32 = 32.0;
const NAME_W: f32 = 180.0;
/// Index and constraint names run long.
const LONG_NAME_W: f32 = 240.0;
const KEY_W: f32 = 40.0;
const TYPE_W: f32 = 200.0;
const NULL_W: f32 = 80.0;
/// The web table sizes its comment column by content, to 240 px at most; an empty one leaves the
/// room to the default.
const COMMENT: Width = Width::W60;
const EMPTY_COMMENT: Width = Width::W30;

/// A column's box: full height, divided from the next.
fn boxed() -> Div {
    row(Space::S0)
        .h_full()
        .min_w_0()
        .pad_x(Space::S4)
        .border_r(px(HAIRLINE))
        .border_color(colours::BORDER.hsla())
        .truncate()
}

fn cell(width: f32) -> Div {
    boxed().flex_none().w(px(width))
}

fn grow() -> Div {
    boxed().flex_1()
}

/// A cell of data rather than copy.
fn data_cell(cell: Div) -> Mark<Div> {
    let cell = cell.font_data().text_color(colours::FG_MUTED.hsla());
    mark("definition-data", cell).font_data()
}

fn line(cx: &gpui::App) -> Div {
    row(Space::S0).h(row_height(cx))
}

/// A table row a spec and a screen reader find by its role.
fn table_row(id: String, cx: &gpui::App) -> Stateful<Div> {
    line(cx).id(SharedString::from(id)).role(gpui::Role::Row)
}

fn head_row(labels: Vec<(Option<f32>, SharedString)>, cx: &gpui::App) -> Div {
    let row = line(cx)
        .bg(colours::BG_ELEVATED.hsla())
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla());
    let last = labels.len() - 1;
    labels
        .into_iter()
        .enumerate()
        .fold(row, |row, (at, (width, label))| {
            let slot = width.map_or_else(grow, cell);
            let slot = slot.when(at == last, |el| el.border_r_0());
            row.child(slot.child(text(label)))
        })
}

fn section(label: SharedString, count: Option<usize>) -> (Div, Div) {
    let label = SharedString::from(label.to_uppercase());
    let mut heading = row(Space::S3)
        .pad_x(Space::S3)
        .tall(Height::ControlSm)
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_SUBTLE.hsla())
        .child(text(label));
    if let Some(count) = count {
        heading = heading.child(div().ml_auto().child(text(count.to_string())));
    }
    (column(Space::S0), heading.mb(Space::S3.px()))
}

/// A headed section whose body opens with the column names of its table.
fn table_section(
    title: SharedString,
    count: usize,
    columns: Vec<(Option<f32>, SharedString)>,
    cx: &gpui::App,
) -> Div {
    let (body, heading) = section(title, Some(count));
    body.child(heading).child(head_row(columns, cx))
}

fn framed(testid: &'static str, body: Div) -> AnyElement {
    mark(testid, body).into_any_element()
}

/// `PK` or `FK`, coloured; keys are never labelled by colour alone.
fn key_text(primary: bool, cx: &gpui::App) -> AnyElement {
    let (colour, label) = if primary {
        (colours::WARN, studio::DEFINITION_PRIMARY_KEY_LABEL)
    } else {
        (colours::INFO, studio::DEFINITION_FOREIGN_KEY_LABEL)
    };
    div()
        .text_color(colour.hsla())
        .child(text(say(label, cx)))
        .into_any_element()
}

fn type_colour(glyph: &str) -> Colour {
    match glyph {
        "symbol-numeric" => colours::SYNTAX_NUMBER,
        "symbol-boolean" => colours::SYNTAX_KEYWORD,
        "calendar" => colours::SYNTAX_CONTROL,
        _ => colours::FG,
    }
}

/// Where a data tab of this table takes a column request: the active one if it is this table's.
fn data_tab(view: &DefinitionView, cx: &mut gpui::App) -> String {
    let tabs = view.tabs.read(cx);
    let key = tabs.key_for("data", None);
    let active = tabs.active_id(&key).and_then(|id| tabs.tab(id));
    if let Some(tab) = active
        && tab.kind == "data"
        && tab.connection_id.as_deref() == Some(view.connection_id.as_str())
        && tab.path == view.path
    {
        return tab.id.clone();
    }
    let open = OpenTab {
        kind: "data".to_owned(),
        connection_id: Some(view.connection_id.clone()),
        path: view.path.clone(),
        state: Json::Null,
        workspace_id: None,
        reuse: true,
        preview: false,
        preview_cohort: false,
        replace: None,
    };
    view.tabs.update(cx, |tabs, cx| tabs.open(open, cx).id)
}

impl DefinitionView {
    fn column_menu(
        &mut self,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_column = Some(name.clone());
        let copied = say(common::COPY_COPIED_NAME_ANNOUNCE, cx);
        let ask = |request: fn(String) -> TabRequest| {
            let (view, name) = (cx.entity().downgrade(), name.clone());
            move |cx: &mut gpui::App| {
                let Some(view) = view.upgrade() else {
                    return;
                };
                let tab = view.update(cx, |view, cx| data_tab(view, cx));
                tab_requests::request(&tab, request(name.clone()), cx);
            }
        };
        let copy = name.clone();
        let items = vec![
            MenuItem::item(
                Entry::new("copy-name", say(common::ACTION_COPY_NAME_LABEL, cx), "copy"),
                move |cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                    announce(copied.clone(), cx);
                },
            ),
            MenuItem::item(
                Entry::new(
                    "add-to-projection",
                    say(studio::DEFINITION_MENU_ADD_TO_PROJECTION_LABEL, cx),
                    "list-selection",
                ),
                ask(TabRequest::Project),
            ),
            MenuItem::item(
                Entry::new(
                    "sort-by",
                    say(studio::DEFINITION_MENU_SORT_BY_LABEL, cx),
                    "sort-precedence",
                ),
                ask(TabRequest::Sort),
            ),
        ];
        open_menu(window, at, items, cx);
        cx.notify();
    }

    fn properties(&self, section_of: &DefinitionSection, cx: &gpui::App) -> AnyElement {
        let (body, heading) = section(section_of.title.clone().into(), Some(section_of.rows.len()));
        let mut body = body.child(heading);
        if section_of.rows.is_empty() {
            body = body.child(
                inline_state(InlineKind::Empty)
                    .child(text(say(studio::DEFINITION_PROPERTIES_EMPTY, cx))),
            );
        }
        for row in &section_of.rows {
            let line = table_row(
                format!("definition-property:{}:{}", section_of.title, row.name),
                cx,
            )
            .child(data_cell(cell(NAME_W).child(text(row.name.clone()))))
            .child(data_cell(grow().child(text(row.value.clone()))))
            .child(
                grow()
                    .border_r_0()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(row.detail.clone().unwrap_or_default())),
            );
            body = body.child(mark("definition-row", line).role(gpui::Role::Row, row.name.clone()));
        }
        mark("definition-properties", body)
            .data("title", section_of.title.clone())
            .into_any_element()
    }

    /// A column's row as a keyboard stop: a press chooses it, and it opens the column's menu.
    fn column_stop(
        &self,
        name: &str,
        stop: FocusHandle,
        row: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (view, pressed) = (cx.entity(), name.to_owned());
        let press: Press = Rc::new(move |_, cx| {
            let pressed = pressed.clone();
            view.update(cx, |view, cx| {
                view.selected_column = Some(pressed);
                cx.notify();
            });
        });
        let (view, asked) = (cx.entity(), name.to_owned());
        let open: MenuAt = Rc::new(move |at, window, cx| {
            let asked = asked.clone();
            view.update(cx, |view, cx| view.column_menu(asked, at, window, cx));
        });
        let id = SharedString::from(format!("definition-column-stop:{name}"));
        pressable(id, &stop, false, Some(press))
            .row_menu(&stop, open)
            .focus_ring()
            .child(row)
    }

    fn columns(
        &self,
        columns: &[&ColumnMeta],
        foreign: &[&str],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (body, heading) = section(say(studio::COMMON_COLUMNS_LABEL, cx), Some(columns.len()));
        let commented = columns
            .iter()
            .any(|c| c.comment.as_ref().is_some_and(|text| !text.is_empty()));
        let comment_w = f32::from(if commented {
            COMMENT.px()
        } else {
            EMPTY_COMMENT.px()
        });
        let mut body = body.child(heading).child(head_row(
            vec![
                (Some(ICON_W), "".into()),
                (Some(NAME_W), say(common::FIELD_NAME_LABEL, cx)),
                (Some(KEY_W), say(common::FIELD_KEY_LABEL, cx)),
                (Some(TYPE_W), say(common::FIELD_TYPE_LABEL, cx)),
                (Some(NULL_W), say(studio::DEFINITION_NULLABLE_LABEL, cx)),
                (None, say(common::STATE_DEFAULT_OPTION, cx)),
                (Some(comment_w), say(common::COMMENT_LABEL, cx)),
            ],
            cx,
        ));
        let names: Rc<Vec<String>> = Rc::new(columns.iter().map(|c| c.name.clone()).collect());
        let listed: Vec<ListRow> = columns
            .iter()
            .map(|c| ListRow::new(c.name.clone(), "definition-row").label(c.name.clone()))
            .collect();
        let view = cx.entity();
        let pick = move |index: usize, _: &mut Window, cx: &mut gpui::App| {
            let Some(name) = names.get(index).cloned() else {
                return;
            };
            view.update(cx, |view, cx| {
                view.selected_column = Some(name);
                cx.notify();
            });
        };
        let keys = roving(listed, &self.column_keys)
            .on_move(pick.clone())
            .on_select(pick);
        for column in columns {
            let glyph = column_type_icon(&column.data_type);
            let selected = self.selected_column.as_deref() == Some(column.name.as_str());
            let key = if column.is_primary_key {
                Some(key_text(true, cx))
            } else {
                foreign
                    .contains(&column.name.as_str())
                    .then(|| key_text(false, cx))
            };
            let mut kind = row(Space::S2).child(
                div()
                    .text_color(type_colour(glyph).hsla())
                    .child(text(column.data_type.clone())),
            );
            if let Some(meaning) = type_text(&column.data_type, cx) {
                kind = kind.child(
                    div()
                        .id(SharedString::from(format!("type-info:{}", column.name)))
                        .text_color(colours::FG_SUBTLE.hsla())
                        .delayed_tooltip(tooltip_of(tooltip_card(meaning)))
                        .child(icon("info")),
                );
            }
            let nullable = if column.nullable {
                studio::COMMON_NULL_VALUE_LABEL
            } else {
                studio::DEFINITION_NOT_NULL_LABEL
            };
            let name = column.name.clone();
            let mut row = table_row(format!("definition-column:{name}"), cx)
                .aria_selected(selected)
                .child(
                    cell(ICON_W)
                        .text_color(type_colour(glyph).hsla())
                        .child(icon(glyph)),
                )
                .child(mark(
                    "definition-column-name",
                    cell(NAME_W).child(text(name.clone())),
                ))
                .child(cell(KEY_W).children(key))
                .child(data_cell(cell(TYPE_W).child(kind)))
                .child(data_cell(cell(NULL_W).child(text(say(nullable, cx)))))
                .child(data_cell(
                    grow().child(text(column.default_expr.clone().unwrap_or_default())),
                ))
                .child(
                    cell(comment_w)
                        .border_r_0()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(column.comment.clone().unwrap_or_default())),
                );
            if selected {
                row = row.bg(colours::SELECT.hsla());
            }
            let stop = keys.stop(&name, cx);
            let row = mark("definition-row", row)
                .focus(&stop)
                .role(gpui::Role::Row, name.clone())
                .selected(selected);
            body = body.child(self.column_stop(&name, stop, row, cx));
        }
        let body = body.on_key_down(move |event, window, cx| keys.key_down(event, window, cx));
        framed("definition-columns", body)
    }

    fn indexes(&self, indexes: &[&IndexMeta], cx: &gpui::App) -> AnyElement {
        let mut body = table_section(
            say(studio::DEFINITION_INDEXES_HEADING_LABEL, cx),
            indexes.len(),
            vec![
                (Some(LONG_NAME_W), say(common::FIELD_NAME_LABEL, cx)),
                (Some(NULL_W), say(common::FIELD_KIND_LABEL, cx)),
                (Some(NULL_W), say(studio::DEFINITION_METHOD_LABEL, cx)),
                (None, say(studio::COMMON_COLUMNS_LABEL, cx)),
            ],
            cx,
        );
        for index in indexes {
            let label = if index.primary {
                Some(studio::DEFINITION_INDEX_PRIMARY_LABEL)
            } else {
                index.unique.then_some(studio::DEFINITION_UNIQUE_LABEL)
            };
            let chip = label.map(|label| {
                badge(SharedString::from(format!(
                    "definition-index-badge-{}",
                    index.name
                )))
                .label(say(label, cx))
            });
            let line = table_row(format!("definition-index:{}", index.name), cx)
                .child(cell(LONG_NAME_W).child(text(index.name.clone())))
                .child(cell(NULL_W).children(chip))
                .child(data_cell(
                    cell(NULL_W).child(text(index.method.clone().unwrap_or_default())),
                ))
                .child(data_cell(
                    grow()
                        .border_r_0()
                        .child(text(format!("({})", index.columns.join(", ")))),
                ));
            body =
                body.child(mark("definition-row", line).role(gpui::Role::Row, index.name.clone()));
        }
        framed("definition-indexes", body)
    }

    fn constraints(&self, rows: &[ConstraintRow], cx: &mut Context<Self>) -> AnyElement {
        let mut body = table_section(
            say(studio::DEFINITION_CONSTRAINTS_HEADING_LABEL, cx),
            rows.len(),
            vec![
                (Some(LONG_NAME_W), say(common::FIELD_NAME_LABEL, cx)),
                (Some(NULL_W), say(common::FIELD_TYPE_LABEL, cx)),
                (None, say(studio::DEFINITION_DEFINITION_LABEL, cx)),
                (Some(NAME_W), say(studio::DEFINITION_TABLE_LABEL, cx)),
            ],
            cx,
        );
        for row in rows {
            let id = format!("{}:{}", row.kind, row.name);
            let kind = match row.kind.as_str() {
                "primaryKey" => key_text(true, cx),
                "foreignKey" | "referencedBy" => key_text(false, cx),
                other => {
                    let label = match other {
                        "unique" => studio::DEFINITION_UNIQUE_LABEL,
                        "check" => studio::DEFINITION_CONSTRAINT_TYPE_CHECK_LABEL,
                        _ => studio::DEFINITION_CONSTRAINT_TYPE_EXCLUSION_LABEL,
                    };
                    badge(SharedString::from(format!(
                        "definition-constraint-badge-{id}"
                    )))
                    .variant(BadgeVariant::Default)
                    .label(say(label, cx))
                    .into_any_element()
                }
            };
            let table = row.referenced_path.clone().map(|target| {
                let table = path::tail(&target).map_or_else(|| target.clone(), |(_, n)| n);
                let tip = say_with(
                    studio::DEFINITION_CONSTRAINT_OPEN_REFERENCED_TOOLTIP,
                    &[("table", table.as_str().into())],
                    cx,
                );
                let view = cx.entity();
                action_button(SharedString::from(format!("definition-reference-{id}")))
                    .label(table)
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Inline)
                    .tooltip(tooltip_card(tip))
                    .on_press(move |_, cx| {
                        view.update(cx, |view, cx| view.open_definition(target.clone(), cx));
                    })
            });
            let line = table_row(format!("definition-constraint:{id}"), cx)
                .child(cell(LONG_NAME_W).child(text(row.name.clone())))
                .child(cell(NULL_W).child(kind))
                .child(data_cell(grow().child(text(row.detail.clone()))))
                .child(cell(NAME_W).border_r_0().children(table));
            body = body.child(mark("definition-row", line).role(gpui::Role::Row, row.name.clone()));
        }
        framed("definition-constraints", body)
    }

    fn open_definition(&mut self, path: String, cx: &mut Context<Self>) {
        let open = OpenTab {
            kind: super::KIND.to_owned(),
            connection_id: Some(self.connection_id.clone()),
            path,
            state: Json::Null,
            workspace_id: None,
            reuse: true,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        self.tabs.update(cx, |tabs, cx| {
            tabs.open(open, cx);
        });
    }

    fn validation(&self, loaded: &Loaded, cx: &gpui::App) -> AnyElement {
        let schema = loaded.definition.document_schema.as_ref();
        let (body, mut heading) =
            section(say(studio::DEFINITION_VALIDATION_HEADING_LABEL, cx), None);
        let chips = schema.map(|s| {
            [
                ("definition-validation-level", s.validation_level.clone()),
                ("definition-validation-action", s.validation_action.clone()),
            ]
        });
        for (testid, value) in chips.into_iter().flatten() {
            if let Some(value) = value {
                heading = heading.child(
                    mark("definition-data", div().child(badge(testid).label(value))).font_data(),
                );
            }
        }
        let mut body = body.child(heading);
        let validator = schema.and_then(|s| s.validator.as_deref());
        let fields = schema
            .filter(|s| s.is_json_schema)
            .and(validator)
            .and_then(definition::schema_fields);
        match (validator, fields) {
            (None, _) => {
                body = body.child(inline_state(InlineKind::Empty).child(text(say(
                    studio::DEFINITION_VALIDATION_NO_VALIDATOR_EMPTY,
                    cx,
                ))));
            }
            (Some(_), Some(fields)) => {
                for field in fields {
                    let chip = field.required.then(|| {
                        badge(SharedString::from(format!(
                            "definition-required-{}",
                            field.name
                        )))
                        .label(say(common::REQUIRED_LABEL, cx))
                    });
                    let line = table_row(format!("definition-field:{}", field.name), cx)
                        .child(data_cell(cell(NAME_W).child(text(field.name.clone()))))
                        .child(data_cell(
                            cell(TYPE_W).child(text(field.bson_type.unwrap_or_default())),
                        ))
                        .child(cell(NULL_W).children(chip))
                        .child(
                            grow()
                                .border_r_0()
                                .child(text(field.description.unwrap_or_default())),
                        );
                    body =
                        body.child(mark("definition-row", line).role(gpui::Role::Row, field.name));
                }
            }
            (Some(raw), None) => {
                body = body.child(code_block("definition-validator", raw));
            }
        }
        framed("definition-validation", body)
    }

    pub(super) fn structure(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(loaded) = &self.loaded else {
            return div().into_any_element();
        };
        let query = if self.search_open {
            self.filter.read(cx).value().to_string()
        } else {
            String::new()
        };
        let matches = |text: &str| matches_query(text, &query);
        let collection = loaded.definition.kind == "collection";
        let properties: Vec<AnyElement> = loaded
            .definition
            .sections
            .iter()
            .map(|s| self.properties(s, cx))
            .collect();
        let mut parts = properties;
        if let Some(meta) = loaded.meta.clone() {
            let foreign: Vec<&str> = meta
                .foreign_keys
                .iter()
                .flat_map(|k| k.columns.iter().map(String::as_str))
                .collect();
            let columns: Vec<&ColumnMeta> =
                meta.columns.iter().filter(|c| matches(&c.name)).collect();
            let indexes: Vec<&IndexMeta> = meta
                .indexes
                .iter()
                .filter(|i| matches(&i.name) || i.columns.iter().any(|c| matches(c)))
                .collect();
            let constraints: Vec<ConstraintRow> =
                definition::constraint_rows(&loaded.definition, &meta)
                    .into_iter()
                    .filter(|r| matches(&r.name))
                    .collect();
            if !collection {
                parts.push(self.columns(&columns, &foreign, cx));
            }
            parts.push(self.indexes(&indexes, cx));
            if !collection {
                parts.push(self.constraints(&constraints, cx));
            }
        }
        if let Some(loaded) = self.loaded.as_ref().filter(|_| collection) {
            parts.push(self.validation(loaded, cx));
        }
        let body = column(Space::S6)
            .id("definition-body")
            .flex_1()
            .min_h_0()
            .pad(Space::S5)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(parts)
            .thumbs();
        mark("definition-body", body)
            .scroll(&self.scroll)
            .into_any_element()
    }
}
