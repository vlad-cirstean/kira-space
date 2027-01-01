//! The UI's text: the web catalog and the number, date and list formats of the browser.

pub mod collate;
pub mod format;
pub mod messages;
mod translator;

pub use kira_messages::message;
pub use translator::{Arg, Translator};
