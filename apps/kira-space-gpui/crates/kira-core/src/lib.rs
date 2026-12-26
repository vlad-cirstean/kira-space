//! State and behaviour of the GPUI app, without widgets: what the web keeps in Pinia stores and
//! composables. Each module is one concern.

pub mod actions;
pub mod ade_pages;
pub mod agents;
pub mod announce;
pub mod approvals;
pub mod background;
pub mod behaviour;
pub mod boot;
pub mod clock;
pub mod commands;
pub mod dialogs;
pub mod external;
pub mod folder;
pub mod heap;
pub mod hosts;
pub mod ids;
pub mod layout;
pub mod log;
pub mod mobile;
pub mod mode;
pub mod opened;
pub mod oplog;
pub mod per_window;
pub mod persisted;
pub mod prompts;
pub mod repos;
pub mod restore;
pub mod runs;
pub mod scripts;
pub mod search_pattern;
pub mod settings;
pub mod shortcuts;
pub mod slices;
pub mod stores;
pub mod streams;
pub mod tabs;
pub mod terminals;
#[cfg(test)]
mod testing;
pub mod text;
pub use kira_ui::timer;
pub mod update;
pub mod view;
pub mod windows;
pub mod work;
pub mod workspace;
