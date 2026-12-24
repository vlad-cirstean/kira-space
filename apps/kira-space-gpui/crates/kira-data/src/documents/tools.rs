//! The head, toolbar and find row of a document tab.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, KeyDownEvent, SharedString, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::view_op::Status;
use kira_studio::{document, path};
use kira_ui::controls::{ButtonVariant, action_button, badge};
use kira_ui::forms::{Offer, Offers, SuggestField, SuggestSource, rank};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::model::SortSpec;

use crate::doc_list::DocList as _;
use crate::documents::DocumentView;
use crate::filter_history::{self, HistoryHost as _};
use crate::paged::{PageHost as _, toggle_find};
use crate::pager::{self, Paged as _};
use crate::run_state::run_state;
use crate::view::{self, node_kind_label, say, say_with};

const SEARCH_EXAMPLE: &str = "{ status: \"active\" }";
const SORT_EXAMPLE: &str = "{ createdAt: -1 }";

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

fn word_start(text: &str, caret: usize) -> usize {
    text[..caret]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
        .map_or(0, |at| {
            at + text[at..].chars().next().map_or(1, char::len_utf8)
        })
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
        let offers = if all {
            offers
        } else {
            rank(offers, &text[from..caret])
        };
        Some(Offers { from, offers })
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
        let mut input = |value: String, placeholder: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let search = input(search.to_owned(), SEARCH_EXAMPLE);
        let order = input(document::sort_text(sort), SORT_EXAMPLE);
        let view = cx.entity().downgrade();
        let mut query_box =
            |id: &'static str, prefix: &'static str, field: Field, input: &Entity<InputState>| {
                let source = Rc::new(FieldSource {
                    view: view.clone(),
                    field,
                });
                cx.new(|cx| SuggestField::new(id, input, source, window, cx).prefix(prefix))
            };
        Self {
            search_box: query_box("document-search", "FILTER", Field::Search, &search),
            sort_box: query_box("document-sort", "SORT", Field::Sort, &order),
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
                    let applies = match event {
                        InputEvent::PressEnter { .. } => true,
                        // Switching tabs takes the box away; the draft waits there, unapplied.
                        InputEvent::Blur => view.on_screen(cx),
                        _ => false,
                    };
                    if applies {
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
        if let Some((_, name)) = target {
            head.push(
                mark("document-target", div().child(text(name.to_owned()))).into_any_element(),
            );
        }
        let kind = node_kind_label("collection", cx);
        head.push(badge("document-kind-badge").label(kind).into_any_element());
        view::view_head(&self.connection_id, &self.path, "json", head, cx)
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let button = |id: &'static str, icon: &'static str, label: SharedString| {
            action_button(id)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .tooltip(tooltip_card(label))
        };
        let press = |f: fn(&mut DocumentView, &mut Window, &mut Context<DocumentView>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| f(view, window, cx));
            }
        };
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
        let add = button("document-add", "add", tip)
            .disabled(why.is_some())
            .on_press(press(|view, window, cx| view.on_add(window, cx)));
        let add = mark("document-add-wrap", div().child(add));
        let mut bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .h(px(32.0))
            .child(
                button(
                    "document-refresh",
                    "refresh",
                    say(common::ACTION_REFRESH_LABEL, cx),
                )
                .tooltip(
                    tooltip_card(say(common::ACTION_REFRESH_LABEL, cx))
                        .shortcut(chord(ShortcutId::ViewRefresh, cx)),
                )
                .disabled(loading)
                .on_press(press(|view, _, cx| view.refresh(cx))),
            )
            .child(
                button(
                    "document-stop",
                    "debug-stop",
                    say(common::ACTION_STOP_LABEL, cx),
                )
                .disabled(!loading)
                .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(pager::separator())
            .child(pager::pager("document-", self, has_page, strategy, cx))
            .child(pager::page_sizes(
                "document-",
                self.page_size,
                Self::set_page_size,
                cx,
            ))
            .child(pager::separator())
            .child(add)
            .child(
                button("document-count", "symbol-number", count_tip)
                    .on_press(press(|view, _, cx| view.count(cx))),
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
            button("document-toolbar-projection", "list-selection", tip)
                .name(say(studio::COMMON_FIELDS_LABEL, cx))
                .pressed(shown.is_some())
                .on_press(move |window, cx| {
                    open.update(cx, |view, cx| view.open_fields(window.mouse_position(), cx));
                }),
        );
        if let Some(count) = &self.state.count {
            let label = view::counted(studio::GRID_ROW_COUNT_STATUS, count.value as i64, cx);
            bar = bar.child(badge("document-row-count-badge").label(label));
        }
        bar = bar
            .child(
                button(
                    "document-expand-all",
                    "expand-all",
                    say(common::ACTION_EXPAND_ALL_LABEL, cx),
                )
                .disabled(!has_page)
                .on_press(press(|view, _, cx| view.set_all_open(true, cx))),
            )
            .child(
                button(
                    "document-collapse-all",
                    "collapse-all",
                    say(common::ACTION_COLLAPSE_ALL_LABEL, cx),
                )
                .disabled(!has_page)
                .on_press(press(|view, _, cx| view.set_all_open(false, cx))),
            )
            .child(
                button(
                    "document-toolbar-search",
                    "search",
                    say(studio::COMMON_SEARCH_PAGE_LABEL, cx),
                )
                .pressed(self.find.open)
                .on_press(press(toggle_find)),
            )
            .child(div().flex_1())
            .child(run_state(
                &self.tab_id,
                &self.chrome.tr,
                &mut self.chrome.tick,
                cx,
            ));
        mark("document-toolbar", bar).into_any_element()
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
        let open = cx.entity();
        let history = action_button("document-filter-history-button")
            .icon("history")
            .variant(ButtonVariant::Toolbar)
            .tooltip(tooltip_card(say(
                studio::COMMON_SAVED_AND_RECENT_FILTERS_LABEL,
                cx,
            )))
            .on_press(move |window, cx| {
                open.update(cx, |view, cx| {
                    view.open_history(window.mouse_position(), cx)
                });
            });
        let view = cx.entity();
        let clear = action_button("document-filter-clear")
            .icon("clear-all")
            .label(say(common::ACTION_CLEAR_LABEL, cx))
            .variant(ButtonVariant::Toolbar)
            .tooltip(tooltip_card(say(studio::COMMON_CLEAR_FILTERS_TOOLTIP, cx)))
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| {
                    view.apply(None, None, window, cx);
                    view.record_history(cx);
                });
            });
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(32.0))
            .border_b_1()
            .border_color(colours::BORDER.hsla())
            .child(history)
            .child(div().flex_1().child(self.filters.search_box.clone()))
            .child(
                div()
                    .w(px(288.0))
                    .flex_none()
                    .child(self.filters.sort_box.clone()),
            )
            .child(clear)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.revert_query(window, cx);
                }
            }));
        let toolbar = mark("document-filter-toolbar", bar);
        let popover = filter_history::popover(self, cx);
        div().child(toolbar).children(popover).into_any_element()
    }
}
