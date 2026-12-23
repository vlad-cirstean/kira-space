//! The SQL console: the language services of its editor.

mod language;
mod mongo;
mod redis;
mod shell;

pub use language::{ConsoleLanguage, MongoNames, format_console};
