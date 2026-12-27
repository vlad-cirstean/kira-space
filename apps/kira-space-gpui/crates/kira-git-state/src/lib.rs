//! Git state of the open repos.

// Declared ahead of their first use: Cargo denies an unused dependency.

pub mod change_requests;
pub mod client;
pub mod commit_detail;
pub mod detail;
pub mod diff;
pub mod files;
pub mod graph;
pub mod graph_order;
pub mod graph_stream;
pub mod graph_view;
pub mod host;
pub mod notice;
pub mod operation;
pub mod ops;
pub mod packed_stream;
pub mod ref_name;
pub mod refs;
pub mod repo_heads;
pub mod repo_settings;
pub mod review;
pub mod review_comments;
pub mod review_files;
pub mod review_ranges;
pub mod review_removed;
pub mod review_repaint;
pub mod review_request;
#[cfg(test)]
mod review_tests;
mod scope;

pub use scope::on_repo_changed;
pub mod search;
pub mod search_state;
pub mod selection;
pub mod session;
pub mod stash;
pub mod store;
#[cfg(test)]
mod testing;
pub mod view_state;
mod walk_reader;
pub mod working;
pub mod worktrees;
pub use scope::Done;
pub mod worktree;
