mod editor;
mod graph;
mod grid;
mod growth;
mod log;
mod start;
mod tabs;
mod terminal;

use crate::env::Args;

/// Runs `subject` and leaves the process; `false` when there is no such subject.
pub(crate) fn run(subject: &str, args: Args) -> bool {
    match subject {
        "grid" => grid::run(args),
        "editor-small" => editor::small(args),
        "editor-large" => editor::large(),
        "response-large" => editor::response(),
        "diff-split" => editor::diff(false, args),
        "diff-unified" => editor::diff(true, args),
        "terminal" => terminal::run(args),
        "graph" => graph::run(args),
        "log" => log::run(args),
        "start" => start::run(args),
        "growth" => growth::run(),
        _ => return false,
    }
    true
}
