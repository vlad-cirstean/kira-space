//! Columns and keywords offered under the WHERE and ORDER BY boxes.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, SharedString, Styled as _, Window, deferred, div,
};
use gpui_component::input::{Enter, Escape, IndentInline, InputState, MoveDown, MoveUp};
use kira_studio::sql::{SqlDialect, ident_needs_quoting, quote_ident};
use kira_ui::forms::form_input;
use kira_ui::overlay::autocomplete::{AutocompleteState, Reply};
use kira_ui::overlay::{Completion, autocomplete};

use crate::grid::DataView;

const MAX_VISIBLE: usize = 12;

const WHERE_KEYWORDS: [&str; 12] = [
    "AND",
    "OR",
    "NOT",
    "NULL",
    "IS NULL",
    "IS NOT NULL",
    "IN",
    "LIKE",
    "BETWEEN",
    "EXISTS",
    "TRUE",
    "FALSE",
];
const WHERE_KEYWORDS_POSTGRES: [&str; 2] = ["ILIKE", "SIMILAR TO"];
const ORDER_BY_KEYWORDS: [&str; 2] = ["ASC", "DESC"];
const ORDER_BY_KEYWORDS_POSTGRES: [&str; 2] = ["NULLS FIRST", "NULLS LAST"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Where,
    OrderBy,
}

struct Offer {
    label: SharedString,
    detail: SharedString,
    kind: &'static str,
    /// What accepting writes: the label, quoted when the server needs it.
    insert: String,
}

/// The open list: what replaces the word at `from` in `field`.
pub(super) struct Suggest {
    field: Field,
    from: usize,
    offers: Vec<Offer>,
    state: AutocompleteState,
}

/// Where the identifier ending at `caret` starts.
fn word_start(text: &str, caret: usize) -> usize {
    text[..caret]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
        .map_or(0, |at| {
            at + text[at..].chars().next().map_or(1, char::len_utf8)
        })
}

/// Prefix matches first, then matches inside; a word typed in full offers nothing.
fn rank(offers: Vec<Offer>, word: &str) -> Vec<Offer> {
    let word = word.to_lowercase();
    if word.is_empty() {
        return Vec::new();
    }
    let (mut starts, mut inside) = (Vec::new(), Vec::new());
    for offer in offers {
        let label = offer.label.to_lowercase();
        if label == word {
            continue;
        }
        if label.starts_with(&word) {
            starts.push(offer);
        } else if label.contains(&word) {
            inside.push(offer);
        }
    }
    starts.append(&mut inside);
    starts.truncate(MAX_VISIBLE);
    starts
}

impl DataView {
    fn field_input(&self, field: Field) -> &Entity<InputState> {
        match field {
            Field::Where => &self.filters.filter,
            Field::OrderBy => &self.filters.order_by,
        }
    }

    fn offers(&self, field: Field, cx: &mut Context<Self>) -> Vec<Offer> {
        let dialect = self.sql_writer(cx).0;
        // The description also holds the columns the projection hides.
        let columns: Vec<(&str, &str)> = match (&self.meta, &self.rows) {
            (Some(meta), _) => meta
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.data_type.as_str()))
                .collect(),
            (None, Some(rows)) => rows
                .page()
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.data_type.as_str()))
                .collect(),
            (None, None) => Vec::new(),
        };
        let (keywords, postgres): (&[&str], &[&str]) = match field {
            Field::Where => (&WHERE_KEYWORDS, &WHERE_KEYWORDS_POSTGRES),
            Field::OrderBy => (&ORDER_BY_KEYWORDS, &ORDER_BY_KEYWORDS_POSTGRES),
        };
        let postgres = if dialect == Some(SqlDialect::Postgres) {
            postgres
        } else {
            &[]
        };
        let columns = columns.into_iter().map(|(name, data_type)| Offer {
            label: name.to_owned().into(),
            detail: data_type.to_owned().into(),
            kind: "symbol-field",
            insert: if ident_needs_quoting(name) {
                quote_ident(dialect, name)
            } else {
                name.to_owned()
            },
        });
        let keywords = keywords.iter().chain(postgres).map(|word| Offer {
            label: (*word).into(),
            detail: "keyword".into(),
            kind: "symbol-keyword",
            insert: (*word).to_owned(),
        });
        columns.chain(keywords).collect()
    }

    /// Lists what completes the word at the caret of `field`, or closes the list.
    pub(super) fn suggest(&mut self, field: Field, cx: &mut Context<Self>) {
        let input = self.field_input(field).read(cx);
        let (text, caret) = (input.value(), input.cursor());
        let from = word_start(&text, caret);
        let offers = rank(self.offers(field, cx), &text[from..caret]);
        self.filters.suggest = (!offers.is_empty()).then_some(Suggest {
            field,
            from,
            offers,
            state: AutocompleteState { selected: Some(0) },
        });
        cx.notify();
    }

    pub(super) fn close_suggest(&mut self, cx: &mut Context<Self>) {
        if self.filters.suggest.take().is_some() {
            cx.notify();
        }
    }

    fn accept_suggest(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut suggest) = self.filters.suggest.take() else {
            return;
        };
        if at >= suggest.offers.len() {
            return;
        }
        let insert = suggest.offers.swap_remove(at).insert;
        let input = self.field_input(suggest.field).clone();
        input.update(cx, |input, cx| {
            let (text, caret) = (input.value(), input.cursor());
            let next = format!("{}{insert}{}", &text[..suggest.from], &text[caret..]);
            let end = suggest.from + insert.len();
            input.set_value(next, window, cx);
            input.set_selected_range(end..end, cx);
        });
        cx.notify();
    }

    /// A list key; the box keeps it while no list is open under `field`.
    fn suggest_key(
        &mut self,
        field: Field,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(suggest) = self.filters.suggest.as_mut().filter(|s| s.field == field) else {
            return;
        };
        let reply = suggest.state.key(suggest.offers.len(), key);
        match reply {
            Reply::Ignored => return,
            Reply::Moved => cx.notify(),
            Reply::Accept(at) => self.accept_suggest(at, window, cx),
            Reply::Dismiss => self.close_suggest(cx),
        }
        cx.stop_propagation();
    }

    /// One query box with its list.
    pub(super) fn query_box(
        &self,
        field: Field,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let list = self
            .filters
            .suggest
            .as_ref()
            .filter(|s| s.field == field)
            .map(|suggest| {
                let items = suggest
                    .offers
                    .iter()
                    .map(|o| {
                        Completion::new(o.label.clone())
                            .detail(o.detail.clone())
                            .kind(o.kind)
                    })
                    .collect();
                autocomplete(items, suggest.state.selected).on_pick(move |at, window, cx| {
                    view.update(cx, |view, cx| view.accept_suggest(at, window, cx));
                })
            });
        div()
            .flex_1()
            .relative()
            .capture_action(cx.listener(move |view, _: &MoveDown, window, cx| {
                view.suggest_key(field, "down", window, cx);
            }))
            .capture_action(cx.listener(move |view, _: &MoveUp, window, cx| {
                view.suggest_key(field, "up", window, cx);
            }))
            .capture_action(cx.listener(move |view, _: &IndentInline, window, cx| {
                view.suggest_key(field, "tab", window, cx);
            }))
            .capture_action(cx.listener(move |view, _: &Enter, window, cx| {
                view.suggest_key(field, "enter", window, cx);
            }))
            .capture_action(cx.listener(move |view, _: &Escape, window, cx| {
                view.suggest_key(field, "escape", window, cx);
            }))
            .child(form_input(id, self.field_input(field)))
            .when_some(list, |host, list| {
                host.child(deferred(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .occlude()
                        // A click on the list must not blur the box, which applies the query.
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .child(list),
                ))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_at_the_caret_is_an_identifier_run() {
        assert_eq!(word_start("quantity > 1 AND pr", 19), 17);
        assert_eq!(word_start("a.b", 3), 0);
        assert_eq!(word_start("é(na", 5), 3);
    }
}
