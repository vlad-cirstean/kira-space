//! The MCP table allow list: no list allows every table, later ones included.

use kira_ui::Fit;
use kira_ui::Height;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::hint;
use kira_ui::list::list_box;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_core::behaviour::query::Needle;
use kira_core::text::t;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::tree_panel::row_height;
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::connections::mcp::lists_tables;
use kira_ui::forms::{form_checkbox, search_field};
use kira_ui::list::{ListRow, virtual_list};
use kira_wire::Json;
use kira_wire::bridge::{ConnectionsIdArgs, DB_MCP_SERVICE_TABLES};

use crate::file_dialog::FileDialog;
use crate::file_form::note;
use crate::paint::{mark, text};

/// The most names the server lists.
const SHOWN_MAX: usize = 5000;

#[derive(Clone)]
struct TableRow {
    name: String,
    /// Listed in the file, gone from the server.
    stale: bool,
}

/// The listing's address and length, the model revision and the search.
pub(crate) type DerivedKey = (usize, usize, u64, SharedString);

pub(crate) struct Derived {
    rows: Vec<TableRow>,
    keys: Vec<ListRow>,
    /// The names of `rows`.
    shown: Vec<String>,
    /// How many of `rows` are chosen.
    on: usize,
    selected: usize,
    total: usize,
    chosen: BTreeSet<String>,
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
            .gap_by(Space::S2)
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
        if chosen.is_some() {
            view = view.children(self.table_list(enabled, cx));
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

    fn table_list(&mut self, enabled: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(id) = self.connection_id(cx) else {
            let unsaved = studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_UNSAVED_BODY;
            let unsaved = note("connection-mcp-tables-offline", t(cx, unsaved, &[]));
            return vec![unsaved.into_any_element()];
        };
        self.tables.listen(
            &id,
            |id, cx| {
                let args = (ConnectionsIdArgs { id: id.to_owned() },);
                let key = Key::new(DB_MCP_SERVICE_TABLES, &args).ok()?;
                let query = Query::new(&key, Keep::Idle, cx);
                let watch = query.observe(cx);
                Some((query, watch))
            },
            cx,
        );
        let Some(query) = self.tables.query() else {
            return Vec::new();
        };
        let state = query.state(cx);
        let Some(listing) = state.data else {
            let loading = studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_LOADING_LABEL;
            let offline = studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_OFFLINE_BODY;
            let retry = |_: &mut Window, cx: &mut App| {
                client::invalidate(&Prefix::method(DB_MCP_SERVICE_TABLES), cx);
            };
            let read = match state.error {
                Some(error) => query_failed(error, retry),
                None => QueryState::Loading,
            };
            let view = query_state(QueryVariant::Inline, read, cx)
                .loading_label(t(cx, loading, &[]))
                .error_label(t(cx, offline, &[]))
                .error_testid("connection-mcp-tables-offline");
            return vec![view.element()];
        };
        let truncated = listing.truncated;
        let derived = self.derived_tables(cx);
        let Derived {
            shown,
            on,
            selected,
            total,
            ..
        } = &*derived;
        let (on, selected, total) = (*on, *selected, *total);
        let every = derived.clone();
        let this = cx.entity().downgrade();
        let bar = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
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
                    this.update(cx, |this, cx| this.toggle_tables(&every.shown, all, cx))
                        .ok();
                }),
            )
            .child(
                search_field(
                    "connection-mcp-tables-search",
                    &self.tables.search,
                    t(cx, common::ACTION_FILTER_LABEL, &[]),
                    t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
                )
                .fit(Fit::Grow),
            )
            .child(note(
                "connection-mcp-tables-count",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_COUNT_LABEL,
                    &[
                        ("selected", selected.to_string().into()),
                        ("total", total.to_string().into()),
                    ],
                ),
            ));
        let body = if derived.rows.is_empty() {
            hint(t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_EMPTY_LABEL,
                &[],
            ))
            .into_any_element()
        } else {
            self.table_rows(derived.clone(), enabled, cx)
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

    /// The listed and the chosen names, searched.
    fn derived_tables(&mut self, cx: &mut Context<Self>) -> Rc<Derived> {
        let search = self.tables.search.read(cx).value();
        let listing = self.tables.query().and_then(|query| query.state(cx).data);
        let stamp = listing.map_or((0, 0), |l| (std::ptr::from_ref(l).addr(), l.tables.len()));
        let key = (stamp.0, stamp.1, self.form.revision, search.clone());
        if let Some(held) = self.tables_memo.held(&key) {
            return held;
        }
        let chosen = self.chosen_tables().unwrap_or_default();
        let live: Vec<&String> = listing
            .map(|l| l.tables.iter().map(|t| &t.r#ref).collect())
            .unwrap_or_default();
        let known: BTreeSet<&String> = live.iter().copied().collect();
        let mut stale: Vec<&String> = chosen.iter().filter(|name| !known.contains(name)).collect();
        stale.sort_by(|a, b| natural_cmp(a, b));
        let needle = Needle::new(&search);
        let rows: Vec<TableRow> = stale
            .into_iter()
            .map(|name| (name, true))
            .chain(live.iter().map(|name| (*name, false)))
            .filter(|(name, _)| needle.matches(name))
            .map(|(name, stale)| TableRow {
                name: name.clone(),
                stale,
            })
            .collect();
        let shown: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
        let derived = Derived {
            keys: shown
                .iter()
                .map(|name| ListRow::new(name.clone(), "connection-mcp-table-row"))
                .collect(),
            on: shown.iter().filter(|n| chosen.contains(*n)).count(),
            selected: chosen.len(),
            total: live.len(),
            shown,
            rows,
            chosen,
        };
        self.tables_memo.keep(key, derived)
    }

    fn table_rows(
        &self,
        derived: Rc<Derived>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stale_label = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_MCP_TABLES_STALE_LABEL,
            &[],
        );
        let height = row_height(cx);
        let keys = derived.keys.clone();
        let count = keys.len();
        let this = cx.entity().downgrade();
        let list = virtual_list(
            "connection-mcp-table-list",
            keys,
            height,
            move |at, _, _| {
                let row = &derived.rows[at.index];
                let checked = derived.chosen.contains(&row.name);
                let this_name = this.clone();
                let (this, name) = (this.clone(), row.name.clone());
                let line = div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S2)
                    .pad_x(Space::S3)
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
                    .child({
                        let (this, name) = (this_name.clone(), row.name.clone());
                        div()
                            .id(("connection-mcp-table-name", at.index))
                            .flex_1()
                            .min_w_0()
                            .on_click(move |_, _, cx| {
                                if enabled {
                                    let names = [name.clone()];
                                    this.update(cx, |this, cx| {
                                        this.toggle_tables(&names, !checked, cx);
                                    })
                                    .ok();
                                }
                            })
                            .child(text(row.name.clone()))
                    })
                    .children(row.stale.then(|| hint(stale_label.clone())));
                mark("connection-mcp-table-row", line)
                    .data("ref", row.name.clone())
                    .into_any_element()
            },
        );
        list_box("connection-mcp-table-box", Height::ListSm)
            .virtual_rows(list, count, height)
            .into_any_element()
    }
}
