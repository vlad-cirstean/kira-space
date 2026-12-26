//! The load, paging and count state every paged view shares. A later request supersedes an
//! earlier one: only the reply that still holds the current stamp lands.

use std::sync::LazyLock;

use kira_wire::model::SortTerm;
use regex::Regex;

use crate::data::{Count, Cursor};
use crate::engine::EngineError;
use crate::page::PagePosition;
pub use kira_core::ids::new_op_uuid as new_op_id;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Loading,
    Error,
    Cancelled,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Loading => "loading",
            Self::Error => "error",
            Self::Cancelled => "cancelled",
        }
    }
}

/// What the caller must do after a failed load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// A newer request owns the view.
    Superseded,
    Shown,
    /// The connection is gone: the tab goes back behind its reconnect button.
    Disconnected,
}

#[derive(Clone, Debug, Default)]
pub struct PagedState {
    pub status: Status,
    pub error: Option<EngineError>,
    pub op_id: Option<String>,
    pub has_more: bool,
    pub next_token: Option<String>,
    pub prev_token: Option<String>,
    pub count: Option<Count>,
    /// Set by a failed count, cleared by the next success.
    pub count_error: Option<String>,
    count_stamp: u64,
}

/// A page to show and the cursor that reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub page_index: i64,
    pub cursor: Cursor,
}

impl Move {
    pub fn to(page_index: i64, page_size: i64) -> Self {
        let page_index = page_index.max(0);
        Self {
            page_index,
            cursor: Cursor::Offset(page_index.saturating_mul(page_size)),
        }
    }
}

impl PagedState {
    /// Starts a load and answers its operation id.
    pub fn begin(&mut self) -> String {
        let op_id = new_op_id();
        self.status = Status::Loading;
        self.op_id = Some(op_id.clone());
        self.error = None;
        op_id
    }

    /// True when `op_id` is still the load the view waits for; applies its position then.
    pub fn apply(&mut self, op_id: &str, position: &PagePosition) -> bool {
        if self.op_id.as_deref() != Some(op_id) {
            return false;
        }
        self.status = Status::Idle;
        self.op_id = None;
        self.has_more = position.has_more;
        self.next_token.clone_from(&position.next_token);
        self.prev_token.clone_from(&position.prev_token);
        true
    }

    pub fn fail(&mut self, op_id: &str, error: EngineError) -> Failed {
        if self.op_id.as_deref() != Some(op_id) {
            return Failed::Superseded;
        }
        self.op_id = None;
        match error.code.as_str() {
            "E_CANCELLED" => self.status = Status::Cancelled,
            "E_ENGINE_DOWN" | "E_CONNECT" => {
                self.status = Status::Idle;
                return Failed::Disconnected;
            }
            _ => {
                self.status = Status::Error;
                let mut error = error;
                if error.code.is_empty() {
                    error.code = "E_QUERY".into();
                }
                self.error = Some(error);
            }
        }
        Failed::Shown
    }

    /// The next page, by token when the engine gave one. `None` while a load runs: a second press
    /// would reuse the stale token.
    pub fn next(&self, page_index: i64, page_size: i64) -> Option<Move> {
        self.step(
            page_index + 1,
            page_size,
            self.next_token.as_ref(),
            Cursor::After,
        )
    }

    pub fn previous(&self, page_index: i64, page_size: i64) -> Option<Move> {
        self.step(
            page_index - 1,
            page_size,
            self.prev_token.as_ref(),
            Cursor::Before,
        )
    }

    fn step(
        &self,
        page_index: i64,
        page_size: i64,
        token: Option<&String>,
        by_token: fn(String) -> Cursor,
    ) -> Option<Move> {
        if self.op_id.is_some() {
            return None;
        }
        let mut to = Move::to(page_index, page_size);
        if let Some(token) = token {
            to.cursor = by_token(token.clone());
        }
        Some(to)
    }

    /// The last page, once a count is known.
    pub fn last(&self, page_size: i64) -> Option<Move> {
        let count = self.count?;
        let pages = (count.value / page_size.max(1) as f64).ceil().max(1.0);
        Some(Move::to(pages as i64 - 1, page_size))
    }

    /// A token only fits the query that made it: every query change drops both.
    pub fn reset_tokens(&mut self) {
        self.next_token = None;
        self.prev_token = None;
    }

    /// A count of the old query answers another question.
    pub fn clear_count(&mut self) {
        self.count = None;
        self.count_error = None;
        self.count_stamp += 1;
    }

    /// Starts a count: answers its stamp and whether to bypass the stale cached value.
    pub fn begin_count(&mut self) -> (u64, bool) {
        self.count_stamp += 1;
        (self.count_stamp, self.count.is_some_and(|c| c.stale))
    }

    /// A failure keeps the previous count.
    pub fn apply_count(&mut self, stamp: u64, result: Result<Count, EngineError>) {
        if stamp != self.count_stamp {
            return;
        }
        match result {
            Ok(count) => {
                self.count = Some(count);
                self.count_error = None;
            }
            Err(error) => self.count_error = Some(error.message),
        }
    }
}

/// The terms a typed ORDER BY names among `columns`, for the header arrows only.
pub fn text_sort_terms(text: &str, columns: &[&str]) -> Vec<SortTerm> {
    static TERM: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?i)^(?:"([^"]+)"|`([^`]+)`|(\w+)\b)\s*(desc|asc)?"#).ok());
    let Some(term) = TERM.as_ref() else {
        return Vec::new();
    };
    text.split(',')
        .filter_map(|raw| {
            let found = term.captures(raw.trim())?;
            let name = found.get(1).or(found.get(2)).or(found.get(3))?.as_str();
            let descending = found
                .get(4)
                .is_some_and(|d| d.as_str().eq_ignore_ascii_case("desc"));
            columns.contains(&name).then(|| SortTerm {
                column: name.to_owned(),
                direction: if descending { "desc" } else { "asc" }.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Strategy;

    #[test]
    fn typed_order_by_names_only_whole_known_columns() {
        let columns = ["id", "Created At", "a", "b"];
        let named = |text: &str| -> Vec<(String, String)> {
            let terms = text_sort_terms(text, &columns);
            terms.into_iter().map(|t| (t.column, t.direction)).collect()
        };
        let want = [
            ("id", "desc"),
            ("Created At", "asc"),
            ("a", "asc"),
            ("b", "asc"),
        ];
        let want = want.map(|(c, d)| (c.to_owned(), d.to_owned()));
        assert_eq!(named(r#"id desc, "Created At" ASC, `a`, b"#), want);
        assert!(named("idx desc").is_empty());
    }

    #[test]
    fn only_the_current_request_lands() {
        let mut state = PagedState::default();
        let first = state.begin();
        let second = state.begin();
        let error = EngineError {
            code: "E_CONNECT".into(),
            message: "gone".into(),
            details: None,
        };
        assert_eq!(state.fail(&first, error.clone()), Failed::Superseded);
        assert_eq!(state.status, Status::Loading);
        assert_eq!(state.next(0, 100), None);
        assert_eq!(state.fail(&second, error.clone()), Failed::Disconnected);
        assert_eq!(state.status, Status::Idle);

        let (stale, _) = state.begin_count();
        state.clear_count();
        state.apply_count(stale, Err(error));
        assert_eq!(state.count_error, None);
    }

    #[test]
    fn a_press_while_a_page_loads_is_a_no_op() {
        let mut state = PagedState {
            next_token: Some("n".into()),
            prev_token: Some("p".into()),
            ..PagedState::default()
        };
        let op = state.begin();
        assert_eq!(state.next(5, 10), None);
        assert_eq!(state.previous(5, 10), None);
        let position = PagePosition {
            offset: None,
            page_size: 10,
            has_more: true,
            next_token: Some("n2".into()),
            prev_token: Some("p2".into()),
            strategy: Strategy::Keyset,
            truncated: false,
        };
        assert!(state.apply(&op, &position));
        assert_eq!(state.next(5, 10).map(|m| m.page_index), Some(6));
        assert_eq!(state.previous(5, 10).map(|m| m.page_index), Some(4));
    }

    #[test]
    fn paging_prefers_tokens_and_offsets_otherwise() {
        let mut state = PagedState::default();
        assert_eq!(state.next(1, 100), Some(Move::to(2, 100)));
        assert_eq!(state.previous(0, 100), Some(Move::to(0, 100)));
        state.next_token = Some("n".into());
        let next = state.next(1, 100).map(|m| m.cursor);
        assert_eq!(next, Some(Cursor::After("n".into())));
        state.count = Some(Count {
            value: 201.0,
            exact: true,
            stale: false,
        });
        assert_eq!(state.last(100), Some(Move::to(2, 100)));
    }
}
