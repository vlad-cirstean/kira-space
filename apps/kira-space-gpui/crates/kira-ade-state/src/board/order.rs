//! The plan's task sequence, before the first-10 cap and the repo filter.

use kira_wire::adewire::{Board, Task};
use kira_wire::model::AdeSettings;

use super::calendar::{Calendar, Estimate, LATER, iso_to_offset, parse_estimate};
use super::graph::BranchGraph;
use super::shelf::{Shelf, shelf_of};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub task_id: String,
    pub kind: String,
    /// [`LATER`] when undated.
    pub day: i64,
    /// Merge day: the last working day of the span.
    pub end: i64,
    pub days: Vec<i64>,
    pub span: i64,
    /// 999 when absent.
    pub pos: usize,
    pub estimate: Option<Estimate>,
    pub done: bool,
}

/// Whether the task merges on a number of its own.
pub fn is_work_kind(kind: &str) -> bool {
    kind == "task"
}

/// Done when every branch of the task's own kind merged into main.
fn is_done(task: &Task, graph: &BranchGraph) -> bool {
    let kind = if task.kind == "review" {
        "review"
    } else {
        "mine"
    };
    let mut own = task
        .branch_ids
        .iter()
        .filter_map(|id| graph.by_branch.get(id.as_str()))
        .filter(|b| b.kind == kind)
        .peekable();
    own.peek().is_some() && own.all(|b| b.merged_into_main)
}

/// Every task, sorted by merge day, then start day, then plan position.
fn entries(
    board: &Board,
    settings: &AdeSettings,
    today: &str,
    graph: &BranchGraph,
    calendar: &Calendar,
) -> Vec<Entry> {
    let mut out: Vec<Entry> = board
        .tasks
        .iter()
        .map(|task| {
            let day = board
                .plan
                .day
                .get(&task.id)
                .map_or(LATER, |iso| iso_to_offset(today, iso));
            let estimate =
                parse_estimate(&task.est, settings.workday_hours, settings.span_day_share);
            let span = if day == LATER {
                1
            } else {
                estimate.map_or(1, |e| e.days)
            };
            let days = if day == LATER {
                vec![LATER]
            } else {
                calendar.span(day, span)
            };
            Entry {
                task_id: task.id.clone(),
                kind: task.kind.clone(),
                day,
                end: days.last().copied().unwrap_or(day),
                days,
                span,
                pos: board
                    .plan
                    .order
                    .iter()
                    .position(|id| *id == task.id)
                    .unwrap_or(999),
                estimate,
                done: is_done(task, graph),
            }
        })
        .collect();
    out.sort_by_key(|e| (e.end, e.day, e.pos));
    out
}

pub struct Sequence<'a> {
    /// Tasks on the Plan.
    pub planned: Vec<Entry>,
    /// Every task, shelved ones included.
    pub all: Vec<Entry>,
    pub graph: BranchGraph<'a>,
    pub calendar: Calendar,
}

pub fn sequence<'a>(board: &'a Board, settings: &AdeSettings, today: &str) -> Sequence<'a> {
    let graph = BranchGraph::new(board);
    let calendar = Calendar::new(today, settings);
    let all = entries(board, settings, today, &graph, &calendar);
    // Shelved tasks leave the Plan sequence but keep a panel and menu entry.
    let planned = all
        .iter()
        .filter(|e| shelf_of(board, &e.task_id) == Shelf::Plan)
        .cloned()
        .collect();
    Sequence {
        planned,
        all,
        graph,
        calendar,
    }
}
