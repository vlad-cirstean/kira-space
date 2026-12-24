//! The MCP table allow list: no list allows every table, later ones included.

use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::behaviour::query::Needle;
use kira_core::text::t;
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::connections::mcp::lists_tables;
use kira_ui::forms::{form_checkbox, search_field};
use kira_ui::list::{ListRow, virtual_list};
use kira_ui::tokens::lengths;
use kira_wire::Json;
use kira_wire::bridge::{ConnectionsIdArgs, DB_MCP_SERVICE_TABLES};
use kira_wire::dbmcp::TablesListing;

use crate::file_dialog::FileDialog;
use crate::file_form::{hint, note};
use crate::paint::{mark, text};
use crate::panel::row_height;
use crate::virtual_box::virtual_box;

/// The most names the server lists.
const SHOWN_MAX: usize = 5000;
const LIST_HEIGHT: f32 = 192.0;

/// The search field and the live listing, read once a list is wanted.
pub(crate) struct TablesView {
    search: Entity<InputState>,
    query: Option<(String, Query<TablesListing>, Subscription)>,
}

impl TablesView {
    pub(crate) fn new(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<FileDialog>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.observe(&search, |_, _, cx| cx.notify()));
        Self {
            search,
            query: None,
        }
    }

    fn listen(&mut self, id: &str, cx: &mut Context<FileDialog>) {
        if self.query.as_ref().is_some_and(|(held, ..)| held == id) {
            return;
        }
        let args = (ConnectionsIdArgs { id: id.to_owned() },);
        self.query = Key::new(DB_MCP_SERVICE_TABLES, &args).ok().map(|key| {
            let query = Query::new(&key, Keep::Idle, cx);
            let watch = query.observe(cx);
            (id.to_owned(), query, watch)
        });
    }
}

#[derive(Clone)]
struct TableRow {
    name: String,
    /// Listed in the file, gone from the server.
    stale: bool,
}

impl FileDialog {
    /// The listed tables; `None` allows all.
    fn chosen_tables(&self) -> Option<BTreeSet<String>> {
        let list = self.leaf_of(&["mcp", "tables"])?.as_array()?;
        Some(
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        )
    }

    fn set_tables(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        let mut names = names;
        names.sort_by(|a, b| natural_cmp(a, b));
        let list = names.into_iter().map(Json::from).collect();
        self.set_leaf(&["mcp", "tables"], Some(Json::Array(list)), cx);
    }

    fn toggle_tables(&mut self, names: &[String], on: bool, cx: &mut Context<Self>) {
        let mut next = self.chosen_tables().unwrap_or_default();
        for name in names {
            if on {
                next.insert(name.clone());
            } else {
                next.remove(name);
            }
        }
        self.set_tables(next.into_iter().collect(), cx);
    }

    pub(crate) fn mcp_tables(
        &mut self,
        kind: &str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_LABEL,
                &[],
            )))
            .child(hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_NOTE_LABEL,
                &[],
            )));
        if !lists_tables(kind) {
            view = view.child(note(
                "connection-mcp-tables-na",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_NA_BODY,
                    &[],
                ),
            ));
            return mark("connection-mcp-tables", view).into_any_element();
        }
        let chosen = self.chosen_tables();
        let this = cx.entity().downgrade();
        view = view
            .child(
                form_checkbox(
                    "connection-mcp-tables-all",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_ALL_LABEL,
                        &[],
                    ),
                )
                .checked(chosen.is_none())
                .disabled(!enabled)
                .on_change(move |all, _, cx| {
                    this.update(cx, |this, cx| {
                        if all {
                            this.set_leaf(&["mcp", "tables"], None, cx);
                        } else {
                            this.set_tables(Vec::new(), cx);
                        }
                    })
                    .ok();
                }),
            )
            .child(hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_ALL_DESCRIPTION,
                &[],
            )));
        if let Some(chosen) = chosen {
            view = view.children(self.table_list(chosen, enabled, cx));
        }
        let enforce = [
            studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_ENFORCE_PARSE_BODY,
            studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_ENFORCE_SCOPE_BODY,
            studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_ENFORCE_EXEMPT_BODY,
        ]
        .map(|m| t(cx, m, &[]))
        .join(" ");
        view = view.child(note("connection-mcp-tables-enforce", enforce));
        mark("connection-mcp-tables", view).into_any_element()
    }

    fn table_list(
        &mut self,
        chosen: BTreeSet<String>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let offline = |cx: &App, message| {
            vec![note("connection-mcp-tables-offline", t(cx, message, &[])).into_any_element()]
        };
        let Some(id) = self.connection_id(cx) else {
            return offline(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_UNSAVED_BODY,
            );
        };
        self.tables.listen(&id, cx);
        let Some((_, query, _)) = &self.tables.query else {
            return Vec::new();
        };
        let state = query.state(cx);
        let Some(listing) = state.data else {
            if state.error.is_some() {
                return offline(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_OFFLINE_BODY,
                );
            }
            return vec![
                hint(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_LOADING_LABEL,
                    &[],
                ))
                .into_any_element(),
            ];
        };
        let truncated = listing.truncated;
        let live: Vec<String> = listing.tables.iter().map(|t| t.r#ref.clone()).collect();
        let total = live.len();
        let known: BTreeSet<&String> = live.iter().collect();
        let mut stale: Vec<String> = chosen
            .iter()
            .filter(|name| !known.contains(name))
            .cloned()
            .collect();
        stale.sort_by(|a, b| natural_cmp(a, b));
        let needle = Needle::new(&self.tables.search.read(cx).value());
        let rows: Vec<TableRow> = stale
            .into_iter()
            .map(|name| TableRow { name, stale: true })
            .chain(live.into_iter().map(|name| TableRow { name, stale: false }))
            .filter(|row| needle.matches(&row.name))
            .collect();
        let shown: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
        let on = shown.iter().filter(|n| chosen.contains(*n)).count();
        let this = cx.entity().downgrade();
        let bar = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(
                form_checkbox(
                    "connection-mcp-tables-select-all",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_SELECT_ALL_LABEL,
                        &[],
                    ),
                )
                .bare()
                .checked(on > 0 && on == shown.len())
                .indeterminate(on > 0 && on < shown.len())
                .disabled(!enabled || shown.is_empty())
                .on_change(move |all, _, cx| {
                    this.update(cx, |this, cx| this.toggle_tables(&shown, all, cx))
                        .ok();
                }),
            )
            .child(div().flex_1().child(search_field(
                "connection-mcp-tables-search",
                &self.tables.search,
                t(cx, common::ACTION_FILTER_LABEL, &[]),
                t(cx, common::ACTION_CLEAR_LABEL, &[]),
            )))
            .child(note(
                "connection-mcp-tables-count",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_COUNT_LABEL,
                    &[
                        ("selected", chosen.len().to_string().into()),
                        ("total", total.to_string().into()),
                    ],
                ),
            ));
        let body = if rows.is_empty() {
            hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_EMPTY_LABEL,
                &[],
            ))
            .into_any_element()
        } else {
            self.table_rows(rows, chosen, enabled, cx)
        };
        let mut views = vec![bar.into_any_element(), body];
        if truncated {
            views.push(
                hint(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_TRUNCATED_BODY,
                    &[("max", SHOWN_MAX.to_string().into())],
                ))
                .into_any_element(),
            );
        }
        views
    }

    fn table_rows(
        &self,
        rows: Vec<TableRow>,
        chosen: BTreeSet<String>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stale_label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_STALE_LABEL,
            &[],
        );
        let height = row_height(cx);
        let keys = rows
            .iter()
            .map(|r| ListRow::new(r.name.clone(), "connection-mcp-table-row"))
            .collect::<Vec<_>>();
        let count = keys.len();
        let this = cx.entity().downgrade();
        let list = virtual_list(
            "connection-mcp-table-list",
            keys,
            height,
            move |at, _, _| {
                let row = &rows[at.index];
                let checked = chosen.contains(&row.name);
                let (this, name) = (this.clone(), row.name.clone());
                let line = div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .px(px(lengths::S_3))
                    .size_full()
                    .child(
                        form_checkbox(
                            format!("connection-mcp-table-{}", row.name),
                            row.name.clone(),
                        )
                        .bare()
                        .checked(checked)
                        .disabled(!enabled)
                        .on_change(move |on, _, cx| {
                            let names = [name.clone()];
                            this.update(cx, |this, cx| this.toggle_tables(&names, on, cx))
                                .ok();
                        }),
                    )
                    .child(div().flex_1().min_w_0().child(text(row.name.clone())))
                    .children(row.stale.then(|| hint(stale_label.clone())));
                mark("connection-mcp-table-row", line)
                    .data("ref", row.name.clone())
                    .into_any_element()
            },
        );
        virtual_box(list, count, height, LIST_HEIGHT).into_any_element()
    }
}
