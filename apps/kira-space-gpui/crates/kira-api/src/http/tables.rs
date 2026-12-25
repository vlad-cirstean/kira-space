//! The four name/value tables of a request. A table is the source while it is typed in; it is
//! rewritten only when the state says something else.

use crate::request::RequestView as _;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::close_button;
use kira_ui::controls::muted;
use kira_ui::forms::{ToggleSize, ToggleVariant};
use kira_ui::overlay::DelayedTooltip as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, Styled as _, Subscription, WeakEntity, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::request::{FieldKind, FormRow, HttpState, Row};
use kira_studio::api::url;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::SuggestSource;
use kira_ui::forms::{
    FieldRow, FieldTable, FieldTableSpec, FieldsChanged, ToggleItem, form_input, toggle_group,
};
use kira_ui::mark::mark;
use kira_ui::overlay::{tooltip_card, tooltip_of};

use super::body::file_caption;
use super::view::HttpView;
use crate::request::{Extra, FieldSource, SharedScope};

type Meta = Rc<RefCell<HashMap<u64, FormRow>>>;
type TypeInputs = Rc<RefCell<HashMap<u64, (Entity<InputState>, Rc<Subscription>)>>>;

pub(super) struct Tables {
    pub params: Entity<FieldTable>,
    pub headers: Entity<FieldTable>,
    pub url_encoded: Entity<FieldTable>,
    pub form_data: Entity<FieldTable>,
    /// What a form-data row holds beyond the table's three texts, by row id.
    meta: Meta,
    types: TypeInputs,
    _subscriptions: Vec<Subscription>,
}

type CellSource =
    Rc<dyn Fn(&Entity<gpui_component::input::TextareaState>) -> Rc<dyn SuggestSource>>;

fn variables_source(scope: &SharedScope) -> CellSource {
    let scope = scope.clone();
    Rc::new(move |_| {
        Rc::new(FieldSource {
            scope: scope.clone(),
            extra: Extra::None,
        })
    })
}

fn spec(prefix: &'static str, scope: &SharedScope, cx: &App) -> FieldTableSpec {
    let say = |m| SharedString::from(t(cx, m, &[]));
    let key = say(common::FIELD_KEY_LABEL);
    let value = say(common::FIELD_VALUE_LABEL);
    let description = say(common::FIELD_DESCRIPTION_LABEL);
    FieldTableSpec {
        prefix: prefix.into(),
        container_testid: format!("{prefix}s-table").into(),
        name_label: key.clone(),
        value_label: value.clone(),
        description_label: description.clone(),
        name_placeholder: key,
        value_placeholder: value,
        description_placeholder: description,
        enabled_name: say(studio::KEY_VALUE_ENABLED_ARIA),
        remove_name: say(common::ACTION_REMOVE_LABEL),
        name_source: Some(variables_source(scope)),
        value_source: Some(variables_source(scope)),
        ..FieldTableSpec::default()
    }
}

impl Tables {
    pub(super) fn new(
        scope: &SharedScope,
        window: &mut Window,
        cx: &mut Context<HttpView>,
    ) -> Self {
        let meta = Meta::default();
        let types = TypeInputs::default();
        let params = spec("http-param", scope, cx);
        let mut headers = spec("http-header", scope, cx);
        headers.show_enabled = true;
        headers.name_placeholder = t(cx, studio::HTTP_HEADERS_NAME_PLACEHOLDER, &[]).into();
        let names = scope.clone();
        headers.name_source = Some(Rc::new(move |_| {
            Rc::new(FieldSource {
                scope: names.clone(),
                extra: Extra::HeaderName,
            })
        }));
        let values = scope.clone();
        headers.value_source = Some(Rc::new(move |name| {
            Rc::new(FieldSource {
                scope: values.clone(),
                extra: Extra::HeaderValue(name.clone()),
            })
        }));
        let mut url_encoded = spec("http-urlencoded", scope, cx);
        url_encoded.show_enabled = true;
        url_encoded.container_testid = "http-urlencoded-table".into();
        let mut form_data = spec("http-formdata", scope, cx);
        form_data.show_enabled = true;
        form_data.container_testid = "http-formdata-table".into();
        let view = cx.weak_entity();
        let cell_meta = meta.clone();
        form_data.value_cell = Some(Rc::new(move |row, blank, _, cx| {
            file_cell(&view, &cell_meta, row, blank, cx)
        }));
        let view = cx.weak_entity();
        let (kind_meta, kind_types) = (meta.clone(), types.clone());
        form_data.trailing = Some(Rc::new(move |row, _, _, cx| {
            kind_cell(&view, &kind_meta, &kind_types, row, cx)
        }));
        let params = cx.new(|cx| FieldTable::new(params, window, cx));
        let headers = cx.new(|cx| FieldTable::new(headers, window, cx));
        let url_encoded = cx.new(|cx| FieldTable::new(url_encoded, window, cx));
        let form_data = cx.new(|cx| FieldTable::new(form_data, window, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &params,
                window,
                |view, table, _: &FieldsChanged, window, cx| {
                    let rows = table.read(cx).rows(cx);
                    view.params_edited(&rows, window, cx);
                },
            ),
            cx.subscribe_in(
                &headers,
                window,
                |view, table, _: &FieldsChanged, window, cx| {
                    let rows = rows_of(&table.read(cx).rows(cx));
                    view.change(window, cx, |state| state.headers = rows);
                },
            ),
            cx.subscribe_in(
                &url_encoded,
                window,
                |view, table, _: &FieldsChanged, window, cx| {
                    let rows = rows_of(&table.read(cx).rows(cx));
                    view.change(window, cx, |state| state.url_encoded = rows);
                },
            ),
            cx.subscribe_in(
                &form_data,
                window,
                |view, table, _: &FieldsChanged, window, cx| {
                    let rows = view.tables.form_rows(&table.read(cx).rows(cx));
                    view.change(window, cx, |state| state.form_data = rows);
                },
            ),
        ];
        Self {
            params,
            headers,
            url_encoded,
            form_data,
            meta,
            types,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn set_filter(&self, filter: &str, cx: &mut App) {
        for table in [
            &self.params,
            &self.headers,
            &self.url_encoded,
            &self.form_data,
        ] {
            table.update(cx, |table, cx| table.set_filter(filter, cx));
        }
    }

    fn form_rows(&self, rows: &[FieldRow]) -> Vec<FormRow> {
        let mut meta = self.meta.borrow_mut();
        rows.iter()
            .map(|r| {
                let entry = meta.entry(r.id).or_default();
                entry.name.clone_from(&r.name);
                entry.value.clone_from(&r.value);
                entry.description.clone_from(&r.description);
                entry.enabled = r.enabled;
                entry.clone()
            })
            .collect()
    }

    /// A choice made on the blank row makes it a real one.
    pub(super) fn promote_form(&self, id: u64, window: &mut Window, cx: &mut App) {
        self.form_data
            .update(cx, |table, cx| table.promote(id, window, cx));
    }

    /// The form rows with `apply` run on the row of table id `id`.
    pub(super) fn edit_form(
        &self,
        id: u64,
        apply: impl FnOnce(&mut FormRow),
        cx: &App,
    ) -> Option<Vec<FormRow>> {
        let shown = self.form_data.read(cx).rows(cx);
        let at = shown.iter().position(|r| r.id == id)?;
        let mut rows = self.form_rows(&shown);
        apply(rows.get_mut(at)?);
        if let Some(row) = rows.get(at) {
            self.meta.borrow_mut().insert(id, row.clone());
        }
        Some(rows)
    }

    pub(super) fn sync(
        &mut self,
        state: &HttpState,
        window: &mut Window,
        cx: &mut Context<HttpView>,
    ) {
        for table in [
            &self.params,
            &self.headers,
            &self.url_encoded,
            &self.form_data,
        ] {
            table.update(cx, |table, cx| {
                table.set_show_descriptions(state.field_descriptions, cx);
            });
        }
        self.sync_params(state, window, cx);
        for (table, rows) in [
            (&self.headers, &state.headers),
            (&self.url_encoded, &state.url_encoded),
        ] {
            if rows_of(&table.read(cx).rows(cx)) != *rows {
                let next: Vec<FieldRow> = rows.iter().map(field_row).collect();
                table.update(cx, |table, cx| table.set_rows(&next, window, cx));
            }
        }
        self.sync_form(state, window, cx);
    }

    fn sync_params(&self, state: &HttpState, window: &mut Window, cx: &mut Context<HttpView>) {
        let wanted: Vec<(String, String)> = url::parse_query(url::split(&state.url).1)
            .into_iter()
            .map(|p| (p.name, p.value))
            .collect();
        let shown = self.params.read(cx).rows(cx);
        let same_pairs = shown
            .iter()
            .filter(|r| !r.name.is_empty() || !r.value.is_empty())
            .map(|r| (r.name.as_str(), r.value.as_str()))
            .eq(wanted.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        let described = |name: &str| {
            state
                .param_descriptions
                .get(name)
                .map_or("", String::as_str)
        };
        let same_notes = shown
            .iter()
            .filter(|r| !r.name.is_empty())
            .all(|r| r.description == described(&r.name));
        if same_pairs && same_notes {
            return;
        }
        let next: Vec<FieldRow> = wanted
            .into_iter()
            .map(|(name, value)| FieldRow {
                id: 0,
                description: described(&name).to_owned(),
                name,
                value,
                enabled: true,
            })
            .collect();
        self.params
            .update(cx, |table, cx| table.set_rows(&next, window, cx));
    }

    fn sync_form(&mut self, state: &HttpState, window: &mut Window, cx: &mut Context<HttpView>) {
        let shown = self.form_data.read(cx).rows(cx);
        if self.form_rows(&shown) != state.form_data {
            let mut meta = self.meta.borrow_mut();
            meta.clear();
            let next: Vec<FieldRow> = state
                .form_data
                .iter()
                .enumerate()
                .map(|(at, row)| {
                    let id = at as u64 + 1;
                    meta.insert(id, row.clone());
                    FieldRow {
                        id,
                        name: row.name.clone(),
                        value: row.value.clone(),
                        description: row.description.clone(),
                        enabled: row.enabled,
                    }
                })
                .collect();
            drop(meta);
            self.form_data
                .update(cx, |table, cx| table.set_rows(&next, window, cx));
        }
        self.sync_types(window, cx);
    }

    /// A content-type field for each file row.
    fn sync_types(&mut self, window: &mut Window, cx: &mut Context<HttpView>) {
        let files: Vec<(u64, String)> = self
            .meta
            .borrow()
            .iter()
            .filter(|(_, row)| row.kind == FieldKind::File)
            .map(|(id, row)| (*id, row.content_type.clone()))
            .collect();
        self.types
            .borrow_mut()
            .retain(|id, _| files.iter().any(|(f, _)| f == id));
        for (id, content_type) in files {
            let existing = self.types.borrow().get(&id).map(|(input, _)| input.clone());
            if let Some(input) = existing {
                if input.read(cx).value() != content_type.as_str() {
                    input.update(cx, |i, cx| i.set_value(content_type, window, cx));
                }
                continue;
            }
            let placeholder = t(cx, studio::HTTP_BODY_CONTENT_TYPE_PLACEHOLDER, &[]);
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(content_type)
            });
            let subscription = cx.subscribe_in(
                &input,
                window,
                move |view, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = input.read(cx).value().to_string();
                        view.set_form_row(id, window, cx, |row| row.content_type = value);
                    }
                },
            );
            self.types
                .borrow_mut()
                .insert(id, (input, Rc::new(subscription)));
        }
    }
}

fn field_row(row: &Row) -> FieldRow {
    FieldRow {
        id: 0,
        name: row.name.clone(),
        value: row.value.clone(),
        description: row.description.clone(),
        enabled: row.enabled,
    }
}

pub(crate) fn rows_of(rows: &[FieldRow]) -> Vec<Row> {
    rows.iter()
        .map(|r| Row::of(&r.name, &r.value, r.enabled, &r.description))
        .collect()
}

fn file_cell(
    view: &WeakEntity<HttpView>,
    meta: &Meta,
    row: u64,
    blank: bool,
    cx: &mut App,
) -> Option<AnyElement> {
    let held = meta.borrow().get(&row).cloned()?;
    if blank || held.kind != FieldKind::File {
        return None;
    }
    let choose = view.clone();
    let mut cell = div()
        .flex()
        .flex_1()
        .items_center()
        .gap_by(Space::S2)
        .min_w_0()
        .child(
            action_button("http-formdata-choose-file")
                .icon("folder-opened")
                .label(t(cx, studio::HTTP_BODY_CHOOSE_FILE_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(move |window, cx| {
                    choose
                        .update(cx, |view, cx| view.choose_form_file(row, window, cx))
                        .ok();
                }),
        );
    if !held.file_name.is_empty() {
        let caption = file_caption(&held.file_name, held.file_size);
        let path = SharedString::from(held.path.clone());
        let clear = view.clone();
        cell = cell
            .child(mark(
                "http-formdata-file-caption",
                muted(caption)
                    .id(SharedString::from(format!("formdata-caption-{row}")))
                    .flex_none()
                    .delayed_tooltip(tooltip_of(tooltip_card(path))),
            ))
            .child(
                close_button(
                    "http-formdata-clear-file",
                    t(cx, studio::HTTP_BODY_CLEAR_FILE_LABEL, &[]),
                )
                .on_press(move |window, cx| {
                    clear
                        .update(cx, |view, cx| {
                            view.set_form_row(row, window, cx, |held| {
                                held.path.clear();
                                held.file_name.clear();
                                held.file_size = 0;
                            });
                        })
                        .ok();
                }),
            );
    }
    Some(cell.into_any_element())
}

fn kind_cell(
    view: &WeakEntity<HttpView>,
    meta: &Meta,
    types: &TypeInputs,
    row: u64,
    cx: &mut App,
) -> Option<AnyElement> {
    let kind = meta.borrow().get(&row).map_or(FieldKind::Text, |r| r.kind);
    let item = |value: &'static str, label| ToggleItem {
        value: value.into(),
        label: t(cx, label, &[]).into(),
        icon: None,
    };
    let items = vec![
        item("text", common::FIELD_TEXT_LABEL),
        item("file", common::FIELD_FILE_LABEL),
    ];
    let chosen = if kind == FieldKind::File {
        "file"
    } else {
        "text"
    };
    let pick = view.clone();
    let mut cell = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_by(Space::S2)
        // The cell is data text; the toggle's words are not.
        .child(
            div().font_ui().child(
                toggle_group("http-formdata-kind", items, vec![chosen.into()])
                    .variant(ToggleVariant::Outline)
                    .size(ToggleSize::Kira)
                    .on_change(move |values, window, cx| {
                        let file = values.iter().any(|v| v.as_ref() == "file");
                        pick.update(cx, |view, cx| {
                            view.set_form_row(row, window, cx, |held| {
                                held.kind = if file {
                                    FieldKind::File
                                } else {
                                    FieldKind::Text
                                };
                            });
                        })
                        .ok();
                    }),
            ),
        );
    if let Some((input, _)) = types.borrow().get(&row) {
        cell = cell.child(
            form_input("http-formdata-content-type", input)
                .label(t(cx, studio::HTTP_BODY_CONTENT_TYPE_PLACEHOLDER, &[]))
                .fit(kira_ui::Fit::Wide(Width::W40)),
        );
    }
    Some(cell.into_any_element())
}
