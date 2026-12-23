//! The SQL console: the language services of its editor.

mod language;
mod mongo;
mod redis;
mod shell;

pub use language::{ConsoleLanguage, MongoNames, ddl_from_cached, format_console};
