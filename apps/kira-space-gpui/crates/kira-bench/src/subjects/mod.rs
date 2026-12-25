mod editor;
mod graph;
mod grid;
mod log;
mod start;
mod terminal;

use crate::env::Args;

/// Runs `subject` and leaves the process; `false` when there is no such subject.
pub(crate) fn run(subject: &str, args: Args) -> bool {
    match subject {
        "grid" => grid::run(args),
        "editor-small" => editor::small(),
        "editor-large" => editor::large(),
        "diff-split" => editor::diff(false),
        "diff-unified" => editor::diff(true),
        "terminal" => terminal::run(),
        "graph" => graph::run(args),
        "log" => log::run(args),
        "start" => start::run(args),
        _ => return false,
    }
    true
}
