//! The SQL console: the language services of its editor.

mod language;
mod mongo;
mod redis;
mod run;
mod shell;
mod view;

pub use language::{ConsoleLanguage, MongoNames, ddl_from_columns, format_console};
pub use run::{ConsoleRun, Executed, ResultSet, Results, execute, outcome, run_all, run_statement};
pub(crate) use view::{ConsoleKind, ConsoleView, KIND};
