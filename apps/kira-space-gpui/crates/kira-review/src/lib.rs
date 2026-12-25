//! File views shared by git and tasks: the changed-files tree, a file, a diff with threads.

pub mod blame;
pub mod changed;
pub mod diff_io;
pub mod diff_view;
pub mod file_io;
pub mod file_view;
mod language;
pub mod model;
pub mod multi_diff;
mod parts;
pub mod review;
pub mod tree;

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_editor as _;
use kira_markdown as _;
use kira_query as _;
use similar as _;
