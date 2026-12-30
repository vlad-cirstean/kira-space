//! The head, toolbar and find row of a document tab.

use kira_core::view::refresh::view_refresh_button;
use kira_ui::controls::tool_button;
use kira_ui::panel::toolbar;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Separator, Width, separator};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, KeyDownEvent, SharedString, Subscription, Window, div,
};
use gpui_component::input::InputState;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::view_op::Status;
use kira_studio::{document, path};
use kira_ui::controls::badge;
use kira_ui::forms::{Offer, Offers, SuggestField, SuggestSource, narrow};
use kira_ui::mark;
use kira_ui::overlay::tooltip::tipped;
use kira_wire::model::SortSpec;

use crate::doc_list::DocList as _;
use crate::documents::DocumentView;
use crate::filter_history::{self, HistoryHost as _, clear_filters_button, history_button};
use crate::paged::{PageHost as _, count_button, press, stop_button, toggle_find};
use crate::pager::{self, Paged as _};
use crate::view::word_start;
use crate::view::{self, node_kind_label, say, say_with};
use kira_core::view::run_state::run_state;

const SEARCH_EXAMPLE: &str = "{ name: 'a' }";
const SORT_EXAMPLE: &str = "{ createdAt: -1, name: 1 }";

const OPERATORS: [&str; 19] = [
    "$eq",
    "$ne",
    "$gt",
    "$gte",
    "$lt",
    "$lte",
    "$in",
    "$nin",
    "$exists",
    "$type",
    "$regex",
    "$options",
    "$and",
    "$or",
    "$nor",
    "$not",
    "$all",
    "$elemMatch",
    "$size",
];
const CONSTRUCTORS: [(&str, &str, usize); 6] = [
    ("ObjectId", "ObjectId('')", 2),
    ("ISODate", "ISODate('')", 2),
    ("Date", "Date('')", 2),
    ("NumberLong", "NumberLong('')", 2),
    ("NumberInt", "NumberInt()", 1),
    ("NumberDecimal", "NumberDecimal('')", 2),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Search,
    Sort,
}

struct FieldSource {
    view: gpui::WeakEntity<DocumentView>,
    field: Field,
}

/// A field name as a shell object key.
fn key_text(name: &str) -> String {
    let bare = !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if bare {
        name.to_owned()
    } else {
        format!("\"{name}\"")
    }
}

impl SuggestSource for FieldSource {
    fn offers(&self, text: &str, caret: usize, all: bool, cx: &mut App) -> Option<Offers> {
        let fields = self
            .view
            .read_with(cx, |view, _| {
                let docs = view.shown.iter().flat_map(|s| s.docs.iter());
                document::field_names(docs.map(|d| d.body.as_str()))
            })
            .ok()?;
        let offer = |label: &str, kind: &'static str, insert: String| Offer {
            kind: Some(kind.into()),
            insert: insert.into(),
            ..Offer::new(label.to_owned())
        };
        let mut offers: Vec<Offer> = std::iter::once("_id")
            .chain(fields.iter().map(String::as_str))
            .map(|name| offer(name, "symbol-field", format!("{}: ", key_text(name))))
            .collect();
        if self.field == Field::Search {
            offers.extend(
                OPERATORS
                    .iter()
                    .map(|o| offer(o, "symbol-keyword", format!("{o}: "))),
            );
            offers.extend(CONSTRUCTORS.iter().map(|(name, insert, back)| Offer {
                caret_back: *back,
                ..offer(name, "symbol-method", (*insert).to_owned())
            }));
        }
        let from = word_start(text, caret);
        let offers = narrow(offers, &text[from..caret], all);
        Some(Offers {
            from,
            to: caret,
            offers,
        })
    }
}

pub(crate) struct Filters {
    search: Entity<InputState>,
    sort: Entity<InputState>,
    search_box: Entity<SuggestField>,
    sort_box: Entity<SuggestField>,
}

impl Filters {
    pub(crate) fn new(
        search: &str,
        sort: Option<&SortSpec>,
        window: &mut Window,
        cx: &mut Context<DocumentView>,
    ) -> Self {
        let mut input = |value, placeholder| view::filled_input(value, placeholder, window, cx);
        let search = input(search.to_owned(), SEARCH_EXAMPLE);
        let order = input(document::sort_text(sort), SORT_EXAMPLE);
        let view = cx.entity().downgrade();
        let filter_prefix = say(common::ACTION_FILTER_LABEL, cx).to_uppercase().into();
        let sort_prefix = say(studio::DOCUMENTS_SORT_LABEL, cx).to_uppercase().into();
        let mut query_box =
            |id: &'static str, prefix: SharedString, field: Field, input: &Entity<InputState>| {
                let source = Rc::new(FieldSource {
                    view: view.clone(),
                    field,
                });
                cx.new(|cx| SuggestField::new(id, input, source, window, cx).prefix(prefix))
            };
        Self {
            search_box: query_box("document-search", filter_prefix, Field::Search, &search),
            sort_box: query_box("document-sort", sort_prefix, Field::Sort, &order),
            search,
            sort: order,
        }
    }

    pub(crate) fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<DocumentView>,
    ) -> Vec<Subscription> {
        [&self.search, &self.sort]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(input, window, |view, _, event, window, cx| {
                    if pager::applies(view, event, cx) {
                        view.apply_query(window, cx);
                    }
                })
            })
            .collect()
    }
}

impl DocumentView {
    fn apply_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.filters.search.read(cx).value().to_string();
        let sort = document::parse_sort(&self.filters.sort.read(cx).value());
        if search != self.search || sort != self.sort {
            self.set_query(search, sort, window, cx);
            self.record_history(cx);
        }
    }

    /// Puts the applied query back in the boxes.
    pub(super) fn revert_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.search.clone();
        let sort = document::sort_text(self.sort.as_ref());
        self.filters
            .search
            .update(cx, |input, cx| input.set_value(search, window, cx));
        self.filters
            .sort
            .update(cx, |input, cx| input.set_value(sort, window, cx));
    }

    pub(super) fn head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let target = path::tail(&self.path);
        let mut head = Vec::new();
        let kind = node_kind_label("collection", cx);
        head.push(badge("document-kind-badge").label(kind).into_any_element());
        let name = target.map_or_else(|| self.path.clone(), |(_, name)| name.to_owned());
        let title = view::Title::new("document-target", name).prefixed();
        view::view_head(
            &self.connection_id,
            &self.path,
            "json",
            title,
            head,
            Vec::new(),
            cx,
        )
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let loading = self.state.status == Status::Loading;
        let has_page = self.shown.is_some();
        let strategy = self
            .shown
            .as_ref()
            .map_or("offset", |s| pager::strategy_name(s.strategy));
        let count_tip: SharedString = match &self.state.count_error {
            Some(error) => {
                let args = [("error", Arg::from(error.as_str()))];
                say_with(studio::COMMON_COUNT_FAILED_TOOLTIP, &args, cx).into()
            }
            None => say(studio::DOCUMENTS_COUNT_RUN_TOOLTIP, cx),
        };
        let why = self.gates(cx).insert;
        let tip = why
            .clone()
            .unwrap_or_else(|| say(studio::DOCUMENTS_ADD_LABEL, cx));
        let add = tool_button("document-add", "add", tip)
            .disabled(why.is_some())
            .on_press(press(cx, |view, window, cx| view.on_add(window, cx)));
        let add = mark("document-add-wrap", div().child(add));
        let mut bar = toolbar()
            .wrap()
            .testid("document-toolbar")
            .child(
                view_refresh_button("document-refresh", cx)
                    .disabled(loading)
                    .on_press(press(cx, |view: &mut DocumentView, _, cx| view.refresh(cx))),
            )
            .child(stop_button("document-stop", loading, cx))
            .child(separator(Separator::Gap))
            .child(pager::pager("document-", self, has_page, strategy, cx))
            .child(pager::page_sizes(
                "document-",
                self.page_size,
                Self::set_page_size,
                cx,
            ))
            .child(separator(Separator::Gap))
            .child(
                count_button(
                    "document-count",
                    count_tip,
                    self.state.count_error.is_some(),
                    false,
                )
                .on_press(press(cx, |view, _, cx| view.count(cx))),
            );
        let shown = self.projection.as_ref().map(Vec::len);
        let tip = match shown {
            Some(shown) => {
                let docs = self.shown.iter().flat_map(|s| s.docs.iter());
                let total = document::field_names(docs.map(|d| d.body.as_str())).len();
                let args = [
                    ("shown", Arg::from(shown as i64)),
                    ("total", Arg::from(total.max(shown) as i64)),
                ];
                say_with(studio::DOCUMENTS_PROJECTION_SHOWN_TOOLTIP, &args, cx).into()
            }
            None => say(studio::COMMON_FIELDS_LABEL, cx),
        };
        let open = view.clone();
        bar = bar.child(
            tool_button("document-toolbar-projection", "list-selection", tip)
                .name(say(studio::COMMON_FIELDS_LABEL, cx))
                .pressed(shown.is_some())
                .bounds_into(self.fields_button.clone())
                .on_press_at(move |drawn, _, cx| {
                    open.update(cx, |view, cx| view.open_fields(drawn.bottom_left(), cx));
                }),
        );
        if let Some(count) = &self.state.count {
            let label = view::counted(studio::GRID_ROW_COUNT_STATUS, count.value as i64, cx);
            bar = bar.child(badge("document-row-count-badge").label(label));
        }
        bar = bar
            .child(
                tool_button(
                    "document-expand-all",
                    "expand-all",
                    say(common::ACTION_EXPAND_ALL_LABEL, cx),
                )
                .disabled(!has_page)
                .on_press(press(cx, |view, _, cx| view.set_all_open(true, cx))),
            )
            .child(
                tool_button(
                    "document-collapse-all",
                    "collapse-all",
                    say(common::ACTION_COLLAPSE_ALL_LABEL, cx),
                )
                .disabled(!has_page)
                .on_press(press(cx, |view, _, cx| view.set_all_open(false, cx))),
            )
            .child(separator(Separator::Gap))
            .child(add)
            .child(
                tool_button(
                    "document-toolbar-search",
                    "search",
                    say(studio::COMMON_SEARCH_PAGE_LABEL, cx),
                )
                .pressed(self.find.open)
                .on_press(press(cx, toggle_find)),
            )
            .child(div().flex_1())
            .child(run_state(
                &self.tab_id,
                &self.chrome.tr,
                &mut self.chrome.tick,
                cx,
            ));
        bar.into_any_element()
    }

    pub(super) fn filter_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = !self.search.trim().is_empty();
        let sorted = self.sort.is_some();
        self.filters.search_box.update(cx, |field, cx| {
            field.set_prefix_active(active, cx);
        });
        self.filters.sort_box.update(cx, |field, cx| {
            field.set_prefix_active(sorted, cx);
        });
        let history = history_button("document-filter-history-button", &self.history, cx);
        let view = cx.entity();
        let clear =
            clear_filters_button("document-filter-clear", cx).on_press(move |window, cx| {
                view.update(cx, |view, cx| {
                    view.apply(None, None, window, cx);
                    view.record_history(cx);
                });
            });
        let bar = toolbar()
            .testid("document-filter-toolbar")
            .child(history)
            .child(tipped(
                "document-search-tip",
                "document-search-tip",
                say(studio::DOCUMENTS_FILTER_TOOLTIP, cx),
                div().flex_1(),
                self.filters.search_box.clone(),
            ))
            .child(tipped(
                "document-sort-tip",
                "document-sort-tip",
                say(studio::DOCUMENTS_SORT_TOOLTIP, cx),
                div().wide(Width::W72).flex_none(),
                self.filters.sort_box.clone(),
            ))
            .child(clear);
        let keys = div()
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.revert_query(window, cx);
                }
            }))
            .child(bar);
        let popover = filter_history::popover(self, cx);
        div().child(keys).children(popover).into_any_element()
    }
}
