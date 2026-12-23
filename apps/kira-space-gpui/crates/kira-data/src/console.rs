//! The SQL console: the language services of its editor.

mod language;
mod mongo;
mod redis;
mod run;
mod shell;

pub use language::{ConsoleLanguage, MongoNames, ddl_from_cached, format_console};
pub use run::{ConsoleRun, Executed, ResultSet, Results, execute, outcome, run_all, run_statement};
