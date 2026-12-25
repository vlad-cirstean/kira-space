//! The Structure pane: properties, columns, indexes, constraints and validation.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, ClipboardItem, Context, Div, Pixels, Point, SharedString, Window, div, px};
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
    Badge, BadgeVariant, ButtonSize, ButtonVariant, InlineKind, Tone, action_button, badge,
    inline_state, note, toned_icon,
};
use kira_ui::forms::{SectionHeading, section_heading};
use kira_ui::list::{ListRow, Roving, roving};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::style::KiraStyle as _;
use kira_ui::table::{
    Cell, ColumnWidth, Table, TableColumn, TableRow, table, table_column, table_row,
};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{IconSize, Space, Width};
use kira_ui::{column, row};
use kira_ui::{icon, mark, text};
use kira_wire::Json;
use kira_wire::model::{ColumnMeta, DefinitionSection, IndexMeta};

use super::{DefinitionView, Loaded};
use crate::view::{say, say_with, type_text};
use kira_core::view::tree_panel::density;

const COMMENT: Width = Width::W60;
const NULLABLE: Width = Width::W20;

fn section(label: SharedString, count: Option<usize>) -> (Div, SectionHeading) {
    let heading = section_heading(label);
    let heading = match count {
        Some(count) => heading.count(count),
        None => heading,
    };
    (column(Space::S3), heading)
}

/// A column whose width follows its content.
fn auto(title: impl Into<SharedString>) -> TableColumn {
    table_column(title).width(ColumnWidth::Auto)
}

/// A definition table at the settings' row height; its rows are `definition-row`.
fn rows_table(
    testid: impl Into<SharedString>,
    columns: impl IntoIterator<Item = TableColumn>,
    rows: impl IntoIterator<Item = TableRow>,
    cx: &gpui::App,
) -> Table {
    table(testid, columns).density(density(cx)).rows(rows)
}

fn definition_row(
    name: impl Into<SharedString>,
    cells: impl IntoIterator<Item = Cell>,
) -> TableRow {
    table_row(cells).testid("definition-row").name(name)
}

/// A value that came from data.
fn value_cell(value: impl Into<SharedString>) -> Cell {
    Cell::data(value).testid("definition-data")
}

fn muted_cell(value: impl Into<SharedString>) -> Cell {
    value_cell(value).ink(colours::FG_MUTED)
}

fn badge_cell(chip: Badge, label: SharedString) -> Cell {
    Cell::element(chip.label(label.clone())).measured(label, Space::S2.px() * 2.0)
}

fn framed(testid: &'static str, body: Div) -> AnyElement {
    mark(testid, body).into_any_element()
}

/// `PK` or `FK`, coloured; keys are never labelled by colour alone.
fn key_cell(primary: bool, cx: &gpui::App) -> Cell {
    let (tone, label) = if primary {
        (Tone::Warn, studio::DEFINITION_PRIMARY_KEY_LABEL)
    } else {
        (Tone::Info, studio::DEFINITION_FOREIGN_KEY_LABEL)
    };
    let label = say(label, cx);
    Cell::element(note(tone, label.clone())).measured(label, px(0.0))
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
        } else {
            let rows = section_of.rows.iter().map(|row| {
                definition_row(
                    row.name.clone(),
                    [
                        muted_cell(row.name.clone()),
                        value_cell(row.value.clone()),
                        Cell::text(row.detail.clone().unwrap_or_default()).ink(colours::FG_SUBTLE),
                    ],
                )
            });
            let testid = format!("definition-properties-table:{}", section_of.title);
            let columns = [auto(""), auto(""), auto("")];
            body = body.child(rows_table(testid, columns, rows, cx).headless());
        }
        mark("definition-properties", body)
            .data("title", section_of.title.clone())
            .into_any_element()
    }

    fn columns(
        &self,
        columns: &[&ColumnMeta],
        foreign: &[&str],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (body, heading) = section(say(studio::COMMON_COLUMNS_LABEL, cx), Some(columns.len()));
        let headed = [
            table_column("").width(ColumnWidth::Content),
            auto(say(common::FIELD_NAME_LABEL, cx)),
            table_column(say(common::FIELD_KEY_LABEL, cx)).width(ColumnWidth::Content),
            auto(say(common::FIELD_TYPE_LABEL, cx)),
            table_column(say(studio::DEFINITION_NULLABLE_LABEL, cx))
                .width(ColumnWidth::Fixed(NULLABLE.px())),
            auto(say(common::STATE_DEFAULT_OPTION, cx)),
            auto(say(common::COMMENT_LABEL, cx)).max_width(COMMENT.px()),
        ];
        let rows: Vec<TableRow> = columns
            .iter()
            .map(|column| self.column_row(column, foreign, cx))
            .collect();
        let columns = rows_table("definition-columns-table", headed, rows, cx)
            .dividers()
            .keys(self.column_roving(columns, cx));
        framed("definition-columns", body.child(heading).child(columns))
    }

    /// Arrows move the stop through the columns and choose the one they reach.
    fn column_roving(&self, columns: &[&ColumnMeta], cx: &mut Context<Self>) -> Roving {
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
        roving(listed, &self.column_keys)
            .on_move(pick.clone())
            .on_select(pick)
    }

    fn column_row(
        &self,
        column: &ColumnMeta,
        foreign: &[&str],
        cx: &mut Context<Self>,
    ) -> TableRow {
        let glyph = column_type_icon(&column.data_type);
        let key = if column.is_primary_key {
            key_cell(true, cx)
        } else if foreign.contains(&column.name.as_str()) {
            key_cell(false, cx)
        } else {
            Cell::text("")
        };
        let mut kind = row(Space::S1).child(text(column.data_type.clone()));
        let mut beside = px(0.0);
        if let Some(meaning) = type_text(&column.data_type, cx) {
            beside = Space::S1.px() + IconSize::Sm.px();
            kind = kind.child(
                toned_icon(Tone::Muted, "info", IconSize::Sm)
                    .id(SharedString::from(format!("type-info:{}", column.name)))
                    .delayed_tooltip(tooltip_of(tooltip_card(meaning))),
            );
        }
        let nullable = if column.nullable {
            studio::COMMON_NULL_VALUE_LABEL
        } else {
            studio::DEFINITION_NOT_NULL_LABEL
        };
        let cells = [
            Cell::element(icon(glyph).sized(IconSize::Sm))
                .ink(type_colour(glyph))
                .measured("", IconSize::Sm.px()),
            Cell::text(column.name.clone()).testid("definition-column-name"),
            key,
            Cell::element(kind)
                .testid("definition-data")
                .data_font()
                .ink(type_colour(glyph))
                .measured(column.data_type.clone(), beside),
            muted_cell(say(nullable, cx)),
            muted_cell(column.default_expr.clone().unwrap_or_default()),
            Cell::text(column.comment.clone().unwrap_or_default()).ink(colours::FG_MUTED),
        ];
        let selected = self.selected_column.as_deref() == Some(column.name.as_str());
        let (pressed, asked) = (column.name.clone(), column.name.clone());
        let (press, menu) = (cx.entity(), cx.entity());
        definition_row(column.name.clone(), cells)
            .key(column.name.clone())
            .selected(selected)
            .on_press(move |_, cx| {
                press.update(cx, |view, cx| {
                    view.selected_column = Some(pressed.clone());
                    cx.notify();
                });
            })
            .on_context_menu(move |at, window, cx| {
                menu.update(cx, |view, cx| {
                    view.column_menu(asked.clone(), at, window, cx);
                });
                cx.stop_propagation();
            })
    }

    fn indexes(&self, indexes: &[&IndexMeta], cx: &gpui::App) -> AnyElement {
        let (body, heading) = section(
            say(studio::DEFINITION_INDEXES_HEADING_LABEL, cx),
            Some(indexes.len()),
        );
        let columns = [
            auto(say(common::FIELD_NAME_LABEL, cx)),
            auto(say(common::FIELD_KIND_LABEL, cx)),
            auto(say(studio::DEFINITION_METHOD_LABEL, cx)),
            auto(say(studio::COMMON_COLUMNS_LABEL, cx)),
        ];
        let rows = indexes.iter().map(|index| {
            let label = if index.primary {
                Some(studio::DEFINITION_INDEX_PRIMARY_LABEL)
            } else {
                index.unique.then_some(studio::DEFINITION_UNIQUE_LABEL)
            };
            let kind = label.map_or_else(
                || Cell::text(""),
                |label| {
                    let id = format!("definition-index-badge-{}", index.name);
                    badge_cell(badge(SharedString::from(id)), say(label, cx))
                },
            );
            definition_row(
                index.name.clone(),
                [
                    Cell::text(index.name.clone()),
                    kind,
                    value_cell(index.method.clone().unwrap_or_default()),
                    muted_cell(format!("({})", index.columns.join(", "))),
                ],
            )
        });
        let table = rows_table("definition-indexes-table", columns, rows, cx).dividers();
        framed("definition-indexes", body.child(heading).child(table))
    }

    fn constraints(&self, rows: &[ConstraintRow], cx: &mut Context<Self>) -> AnyElement {
        let (body, heading) = section(
            say(studio::DEFINITION_CONSTRAINTS_HEADING_LABEL, cx),
            Some(rows.len()),
        );
        let columns = [
            auto(say(common::FIELD_NAME_LABEL, cx)),
            auto(say(common::FIELD_TYPE_LABEL, cx)),
            auto(say(studio::DEFINITION_DEFINITION_LABEL, cx)),
            auto(say(studio::DEFINITION_TABLE_LABEL, cx)),
        ];
        let rows: Vec<TableRow> = rows
            .iter()
            .map(|row| self.constraint_row(row, cx))
            .collect();
        let table = rows_table("definition-constraints-table", columns, rows, cx).dividers();
        framed("definition-constraints", body.child(heading).child(table))
    }

    fn constraint_row(&self, row: &ConstraintRow, cx: &mut Context<Self>) -> TableRow {
        let id = format!("{}:{}", row.kind, row.name);
        let kind = match row.kind.as_str() {
            "primaryKey" => key_cell(true, cx),
            "foreignKey" | "referencedBy" => key_cell(false, cx),
            other => {
                let label = match other {
                    "unique" => studio::DEFINITION_UNIQUE_LABEL,
                    "check" => studio::DEFINITION_CONSTRAINT_TYPE_CHECK_LABEL,
                    _ => studio::DEFINITION_CONSTRAINT_TYPE_EXCLUSION_LABEL,
                };
                let chip = badge(SharedString::from(format!(
                    "definition-constraint-badge-{id}"
                )));
                badge_cell(chip.variant(BadgeVariant::Default), say(label, cx))
            }
        };
        let referenced = row.referenced_path.clone().map_or_else(
            || Cell::text(""),
            |target| {
                let table = path::tail(&target).map_or_else(|| target.clone(), |(_, n)| n);
                let tip = say_with(
                    studio::DEFINITION_CONSTRAINT_OPEN_REFERENCED_TOOLTIP,
                    &[("table", table.as_str().into())],
                    cx,
                );
                let view = cx.entity();
                let link = action_button(SharedString::from(format!("definition-reference-{id}")))
                    .label(table.clone())
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Inline)
                    .tooltip(tooltip_card(tip))
                    .on_press(move |_, cx| {
                        view.update(cx, |view, cx| view.open_definition(target.clone(), cx));
                    });
                Cell::element(link).measured(table, px(0.0))
            },
        );
        definition_row(
            row.name.clone(),
            [
                Cell::text(row.name.clone()),
                kind,
                muted_cell(row.detail.clone()),
                referenced,
            ],
        )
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
                heading = heading.action(badge(testid).data_font(true).label(value));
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
                let rows: Vec<TableRow> = fields
                    .into_iter()
                    .map(|field| {
                        let required = if field.required {
                            let id = format!("definition-required-{}", field.name);
                            let chip = badge(SharedString::from(id));
                            badge_cell(chip, say(common::REQUIRED_LABEL, cx))
                        } else {
                            Cell::text("")
                        };
                        definition_row(
                            field.name.clone(),
                            [
                                value_cell(field.name),
                                value_cell(field.bson_type.unwrap_or_default()),
                                required,
                                Cell::text(field.description.unwrap_or_default())
                                    .ink(colours::FG_MUTED),
                            ],
                        )
                    })
                    .collect();
                let columns = [auto(""), auto(""), auto(""), auto("")];
                let table = rows_table("definition-fields-table", columns, rows, cx).headless();
                body = body.child(table);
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
