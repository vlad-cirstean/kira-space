//! Which of the Plan, Later and Backlog a task is on.

use std::collections::HashSet;

use kira_wire::adewire::Board;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Plan,
    Later,
    Backlog,
}

impl Shelf {
    /// As the wire names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Later => "later",
            Self::Backlog => "backlog",
        }
    }
}

/// Backlog by flag; Later is any undated task.
pub fn shelf_of(board: &Board, task_id: &str) -> Shelf {
    if board.plan.backlog.iter().any(|id| id == task_id) {
        Shelf::Backlog
    } else if board.tasks.iter().any(|t| t.id == task_id) && !board.plan.day.contains_key(task_id) {
        Shelf::Later
    } else {
        Shelf::Plan
    }
}

/// Ids of one shelf in plan order; a live task without a plan row sorts last.
pub fn shelf_ids(board: &Board, shelf: Shelf) -> Vec<String> {
    let in_order: HashSet<&str> = board.plan.order.iter().map(String::as_str).collect();
    board
        .plan
        .order
        .iter()
        .chain(
            board
                .tasks
                .iter()
                .map(|t| &t.id)
                .filter(|id| !in_order.contains(id.as_str())),
        )
        .filter(|id| shelf_of(board, id) == shelf)
        .cloned()
        .collect()
}

/// The board as the backend leaves it after shelving: before `before`, else after the shelf's
/// last task.
pub fn shelve(board: &mut Board, task_id: &str, shelf: Shelf, before: Option<&str>) {
    let on_shelf: HashSet<String> = shelf_ids(board, shelf)
        .into_iter()
        .filter(|id| id != task_id)
        .collect();
    let mut order: Vec<String> = board.plan.order.clone();
    order.retain(|id| id != task_id);
    let at = match before {
        Some(before) => order.iter().position(|id| id == before),
        None => order
            .iter()
            .rposition(|id| on_shelf.contains(id))
            .map(|i| i + 1),
    };
    order.insert(at.unwrap_or(order.len()), task_id.to_string());
    let mut keep: HashSet<String> = board.plan.backlog.iter().cloned().collect();
    if shelf == Shelf::Backlog {
        keep.insert(task_id.to_string());
    } else {
        keep.remove(task_id);
    }
    board.plan.day.remove(task_id);
    board.plan.backlog = order
        .iter()
        .filter(|id| keep.contains(*id))
        .cloned()
        .collect();
    board.plan.order = order;
}
