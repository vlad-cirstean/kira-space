//! The SQL console: the language services of its editor.

mod language;
mod mongo;
mod names;
mod redis;
mod run;
mod schema_dialog;
mod view;

pub use kira_studio::data::{Executed, execute};
pub use language::{ConsoleLanguage, MongoNames, ddl_from_columns};
pub use names::{TreeNames, tree_names};
pub use run::{ConsoleRun, ResultSet, Results, outcome, run_all, run_statement};
pub(crate) use schema_dialog::{SchemaHost, open_schema};
pub(crate) use view::{ConsoleKind, ConsoleView, KIND};
