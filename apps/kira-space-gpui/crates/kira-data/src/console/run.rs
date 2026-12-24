//! What a console runs and keeps: the statements under the caret, the run in flight and its result
//! sets.

use std::rc::Rc;

use crate::doc_list::{self, Doc};
use gpui::{App, Task};
use kira_studio::engine::{self, EngineError};
use kira_studio::frame::{self, Frame, Payload, Transaction};
use kira_studio::page::{DocumentPage, KeyValuePage, Page, TabularPage};
use kira_studio::sql::{LexOptions, RunOutcome, SqlDialect, split_statements, statement_at_cursor};
use kira_studio::view_op::{Failed, PagedState, Status};
use kira_wire::queryplan;
use serde_json::json;

/// A parsed `EXPLAIN` of one statement, under the threshold its verdict used.
pub struct PlanResult {
    pub plan: queryplan::Plan,
    pub statement: String,
    pub threshold_rows: i64,
}

/// What a result set holds: a page of rows, or a plan. A page of another shape draws nothing.
pub enum Body {
    Page(Option<Rc<TabularPage>>),
    Documents(Documents),
    KeyValue(Rc<KeyValuePage>),
    Plan(Rc<PlanResult>),
}

impl Body {
    pub(super) fn table(&self) -> Option<&Rc<TabularPage>> {
        match self {
            Self::Page(table) => table.as_ref(),
            Self::Documents(_) | Self::KeyValue(_) | Self::Plan(_) => None,
        }
    }

    pub(super) fn documents(&self) -> Option<&Documents> {
        match self {
            Self::Documents(documents) => Some(documents),
            Self::Page(_) | Self::KeyValue(_) | Self::Plan(_) => None,
        }
    }

    /// The rows a cut result holds; `None` when it is whole.
    pub(super) fn cut_at(&self) -> Option<usize> {
        match self {
            Self::Page(table) => table
                .as_ref()
                .filter(|page| page.position.truncated)
                .map(|page| page.row_count),
            Self::Documents(documents) => documents.cut_at,
            Self::KeyValue(page) => page.position.truncated.then_some(page.row_count),
            Self::Plan(_) => None,
        }
    }
}

/// A page of documents.
pub struct Documents {
    pub(super) docs: Rc<Vec<Doc>>,
    cut_at: Option<usize>,
}

impl Documents {
    fn new(page: &DocumentPage) -> Self {
        Self {
            docs: Rc::new(doc_list::docs_of(page)),
            cut_at: page.position.truncated.then_some(page.row_count),
        }
    }
}

/// Result sets one tab keeps; only results of earlier runs are evicted for it.
const MAX_RESULTS: usize = 50;

pub(super) fn lex_options(kind: &str) -> LexOptions {
    LexOptions {
        slash_comments: kind == "mongodb",
        ..LexOptions::for_dialect(SqlDialect::of_kind(kind))
    }
}

/// The statement Run takes: the one at `cursor`, a byte offset into `text`.
pub fn run_statement(text: &str, cursor: usize, kind: &str) -> Option<String> {
    statement_at_cursor(text, cursor, &lex_options(kind)).map(|s| s.text)
}

/// The statements Run all takes.
pub fn run_all(text: &str, kind: &str) -> Vec<String> {
    split_statements(text, &lex_options(kind))
        .into_iter()
        .map(|s| s.text)
        .collect()
}

/// What an `execute` answers.
pub struct Executed {
    pub pages: Vec<Page>,
    pub transaction: Option<Transaction>,
}

/// Runs `statements` as one operation: the adapter is all or nothing.
pub fn execute(
    op_id: &str,
    tab_id: &str,
    connection_id: &str,
    path: &str,
    statements: &[String],
    cx: &mut App,
) -> Task<Result<Executed, EngineError>> {
    fn broken(message: impl Into<String>) -> EngineError {
        EngineError {
            code: String::new(),
            message: message.into(),
            details: None,
        }
    }
    let Some(engine) = engine::engine(cx) else {
        return Task::ready(Err(broken("the engine stream is not available")));
    };
    let payload = json!({
        "opId": op_id,
        "tabId": tab_id,
        "connectionId": connection_id,
        "path": path,
        "statements": statements,
    });
    let reply = engine.request("data:execute", payload, cx);
    cx.spawn(async move |_| {
        let bytes = reply.await?;
        match frame::decode(&bytes).map_err(|error| broken(error.to_string()))? {
            Frame::Response { result, .. } => match result? {
                Payload::Execute { pages, transaction } => Ok(Executed { pages, transaction }),
                _ => Err(broken("data:execute: unexpected reply")),
            },
            Frame::Event { .. } => Err(broken("data:execute: answered by an event")),
        }
    })
}

/// What a run tells the transaction tracker: the server's own state wins over the statements.
pub fn outcome(reply: &Result<Executed, EngineError>) -> RunOutcome {
    match reply {
        Ok(executed) => RunOutcome {
            failed: None,
            open: executed.transaction.map(|t| t == Transaction::Open),
        },
        Err(error) => RunOutcome::failure(error.details.as_ref()),
    }
}

/// One result set. `seq` never repeats in a tab, so it survives an earlier one closing.
pub struct ResultSet<P> {
    pub seq: u64,
    pub page: P,
}

/// The result sets of one tab, in the order they ran.
pub struct Results<P> {
    items: Vec<ResultSet<P>>,
    active: Option<u64>,
    next_seq: u64,
}

impl<P> Default for Results<P> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: None,
            next_seq: 0,
        }
    }
}

impl<P> Results<P> {
    pub fn items(&self) -> &[ResultSet<P>] {
        &self.items
    }

    pub fn active(&self) -> Option<&ResultSet<P>> {
        self.items.iter().find(|r| Some(r.seq) == self.active)
    }

    pub fn select(&mut self, seq: u64) {
        if self.items.iter().any(|r| r.seq == seq) {
            self.active = Some(seq);
        }
    }

    /// Adds one run's pages and shows the first. `append` keeps what earlier runs returned.
    pub fn push(&mut self, pages: Vec<P>, append: bool) {
        if !append {
            self.items.clear();
            self.active = None;
        }
        let added = pages.len();
        let first = (added > 0).then_some(self.next_seq);
        for page in pages {
            self.items.push(ResultSet {
                seq: self.next_seq,
                page,
            });
            self.next_seq += 1;
        }
        let over = self.items.len().saturating_sub(MAX_RESULTS);
        self.items.drain(..over.min(self.items.len() - added));
        self.active = first.or(self.active);
    }

    fn at(&self, seq: u64) -> Option<usize> {
        self.items.iter().position(|r| r.seq == seq)
    }

    /// Closing the shown result selects the next, else the previous.
    pub fn close(&mut self, seq: u64) {
        let Some(at) = self.at(seq) else {
            return;
        };
        self.items.remove(at);
        if self.active == Some(seq) {
            let next = self.items.get(at).or_else(|| self.items.last());
            self.active = next.map(|r| r.seq);
        }
    }

    pub fn close_others(&mut self, seq: u64) {
        if self.at(seq).is_some() {
            self.items.retain(|r| r.seq == seq);
            self.active = Some(seq);
        }
    }

    pub fn close_to_the_right(&mut self, seq: u64) {
        let Some(at) = self.at(seq) else {
            return;
        };
        self.items.truncate(at + 1);
        if self.active().is_none() {
            self.active = Some(seq);
        }
    }
}

/// The run of one tab: at most one is waited for.
#[derive(Default)]
pub struct ConsoleRun {
    state: PagedState,
    pub results: Results<Body>,
}

impl ConsoleRun {
    pub fn status(&self) -> Status {
        self.state.status
    }

    pub fn error(&self) -> Option<&EngineError> {
        self.state.error.as_ref()
    }

    /// Starts a run and answers its operation id.
    pub fn begin(&mut self) -> String {
        self.state.begin()
    }

    /// Ends `op_id` with nothing of its own to apply. `false` when it was stopped or superseded.
    pub fn finish(&mut self, op_id: &str) -> bool {
        if self.state.op_id.as_deref() != Some(op_id) {
            return false;
        }
        self.state.op_id = None;
        self.state.status = Status::Idle;
        true
    }

    pub fn awaits(&self, op_id: &str) -> bool {
        self.state.op_id.as_deref() == Some(op_id)
    }

    /// Stops waiting and answers the operation to cancel.
    pub fn stop(&mut self) -> Option<String> {
        let op_id = self.state.op_id.take()?;
        self.state.status = Status::Cancelled;
        Some(op_id)
    }

    /// Applies the reply of `op_id`. A stopped or superseded run changes nothing.
    pub fn landed(
        &mut self,
        op_id: &str,
        reply: Result<Executed, EngineError>,
        append: bool,
    ) -> Failed {
        if self.state.op_id.as_deref() != Some(op_id) {
            return Failed::Superseded;
        }
        match reply {
            Ok(executed) => {
                self.state.op_id = None;
                self.state.status = Status::Idle;
                let pages = executed
                    .pages
                    .into_iter()
                    .map(|page| match page {
                        Page::Tabular(table) => Body::Page(Some(Rc::new(table))),
                        Page::Document(page) => Body::Documents(Documents::new(&page)),
                        Page::KeyValue(page) => Body::KeyValue(Rc::new(page)),
                        _ => Body::Page(None),
                    })
                    .collect();
                self.results.push(pages, append);
                Failed::Shown
            }
            Err(error) => self.state.fail(op_id, error),
        }
    }
}

#[cfg(test)]
mod tests;
