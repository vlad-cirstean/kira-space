//! The saved view of a step: scroll, selection, expansion and widths.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, Task};
use kira_grid::{Pos, Selection};
use kira_query::client;
use kira_wire::bridge::{
    PROOF_SERVICE_SET_VIEW_STATE, PROOF_SERVICE_VIEW_STATE, ProofRevArgs, ProofSetViewStateArgs,
};
use kira_wire::proof::{self, ViewState};

/// Quiet time before a changed view is written.
const PERSIST_AFTER: Duration = Duration::from_millis(300);

/// The saved views of one revision, kept so that a tab switched back to restores without a read.
pub(super) struct ViewStates {
    /// `None` until read.
    steps: Option<HashMap<i64, ViewState>>,
    pub failed: bool,
}

impl ViewStates {
    pub(super) fn load(session: &str, rev: i64, cx: &mut gpui::App) -> Entity<Self> {
        let args = ProofRevArgs {
            session_id: session.to_owned(),
            rev,
        };
        let call = client::call(PROOF_SERVICE_VIEW_STATE, (args,), cx);
        cx.new(|cx| {
            cx.spawn(async move |this, cx| {
                let entries = call.wait().await;
                this.update(cx, |this: &mut Self, cx| {
                    this.failed = entries.is_err();
                    let entries = entries.unwrap_or_default();
                    this.steps = Some(entries.into_iter().map(|e| (e.ordinal, e.state)).collect());
                    cx.notify();
                })
                .ok();
            })
            .detach();
            Self {
                steps: None,
                failed: false,
            }
        })
    }

    /// `None` until read; a step never saved reads as untouched.
    pub(super) fn step(&self, ordinal: i64) -> Option<ViewState> {
        let steps = self.steps.as_ref()?;
        Some(steps.get(&ordinal).cloned().unwrap_or_default())
    }
}

/// Writes one step's view to the backend once it rests, and at the latest when the step closes.
pub(super) struct Saver {
    session: String,
    rev: i64,
    ordinal: i64,
    states: Entity<ViewStates>,
    latest: Option<ViewState>,
    written: Option<ViewState>,
    waiting: Option<Task<()>>,
}

impl Saver {
    pub(super) fn new(session: &str, rev: i64, ordinal: i64, states: Entity<ViewStates>) -> Self {
        Self {
            session: session.to_owned(),
            rev,
            ordinal,
            states,
            latest: None,
            written: None,
            waiting: None,
        }
    }

    pub(super) fn ordinal(&self) -> i64 {
        self.ordinal
    }

    /// The view as it was restored: nothing to write until it differs.
    pub(super) fn start(&mut self, state: ViewState) {
        self.latest = Some(state.clone());
        self.written = Some(state);
    }

    /// Takes the view as drawn now; `true` when it changed and a write is due.
    pub(super) fn take(&mut self, state: ViewState, cx: &mut gpui::App) -> bool {
        if self.latest.is_none() || self.latest.as_ref() == Some(&state) {
            return false;
        }
        self.latest = Some(state.clone());
        let ordinal = self.ordinal;
        self.states.update(cx, |states, _| {
            if let Some(steps) = &mut states.steps {
                steps.insert(ordinal, state);
            }
        });
        true
    }

    pub(super) fn write_later<V: 'static>(
        &mut self,
        saver: fn(&mut V) -> &mut Saver,
        cx: &mut Context<V>,
    ) {
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PERSIST_AFTER).await;
            this.update(cx, |this, cx| saver(this).write(cx)).ok();
        }));
    }

    pub(super) fn write(&mut self, cx: &mut gpui::App) {
        let Some(state) = self.latest.clone() else {
            return;
        };
        if self.written.as_ref() == Some(&state) {
            return;
        }
        self.written = Some(state.clone());
        let args = ProofSetViewStateArgs {
            session_id: self.session.clone(),
            rev: self.rev,
            ordinal: self.ordinal,
            state,
        };
        let call = client::call(PROOF_SERVICE_SET_VIEW_STATE, (args,), cx);
        cx.spawn(async move |_| call.wait().await).detach();
    }
}

fn number(value: impl TryInto<i64>) -> i64 {
    value.try_into().unwrap_or(i64::MAX)
}

pub(super) fn selection_saved(selection: &Selection) -> Option<proof::Selection> {
    let mut saved = proof::Selection::default();
    let kind = match selection {
        Selection::None => return None,
        Selection::Cells { anchor, head } if anchor == head => {
            saved.row = Some(number(head.row));
            saved.col = Some(number(head.column));
            "cell"
        }
        Selection::Cells { anchor, head } => {
            saved.anchor_row = Some(number(anchor.row));
            saved.anchor_col = Some(number(anchor.column));
            saved.row = Some(number(head.row));
            saved.col = Some(number(head.column));
            "range"
        }
        Selection::Rows { rows, .. } => {
            saved.rows = rows.iter().map(|&row| number(row)).collect();
            "row"
        }
        Selection::Columns { columns, .. } => {
            saved.cols = columns.iter().map(|&at| number(at)).collect();
            "column"
        }
    };
    kind.clone_into(&mut saved.kind);
    Some(saved)
}

/// `None` when the saved selection does not fit a grid of `rows` by `columns`.
pub(super) fn selection_restored(
    saved: &proof::Selection,
    rows: u64,
    columns: usize,
) -> Option<Selection> {
    let row = |at: Option<i64>| u64::try_from(at?).ok().filter(|&at| at < rows);
    let col = |at: Option<i64>| usize::try_from(at?).ok().filter(|&at| at < columns);
    let pos = |r, c| {
        Some(Pos {
            row: row(r)?,
            column: col(c)?,
        })
    };
    match saved.kind.as_str() {
        "cell" => pos(saved.row, saved.col).map(Selection::cell),
        "range" => Some(Selection::Cells {
            anchor: pos(saved.anchor_row, saved.anchor_col)?,
            head: pos(saved.row, saved.col)?,
        }),
        "row" => {
            let kept: BTreeSet<u64> = saved.rows.iter().filter_map(|&at| row(Some(at))).collect();
            let anchor = *kept.first()?;
            Some(Selection::Rows { rows: kept, anchor })
        }
        "column" => {
            let kept: BTreeSet<usize> = saved.cols.iter().filter_map(|&at| col(Some(at))).collect();
            let anchor = *kept.first()?;
            Some(Selection::Columns {
                columns: kept,
                anchor,
            })
        }
        _ => None,
    }
}
