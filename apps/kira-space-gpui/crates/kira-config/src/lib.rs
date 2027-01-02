//! Config as files: YAML, schema checks, references and config folders.

#![forbid(unsafe_code)]

mod docs;
mod folder;
mod form;
mod pointer;
mod problem;
mod projection;
mod refcheck;
mod refs;
mod resolve;
mod schema;
mod skip;
#[cfg(test)]
mod testing;
pub mod text;
mod view;
mod walk;
mod watch;
mod yaml;

pub use docs::{DOCS_FILE, DocModel, DocOption, render_agents_md};
pub use folder::{Entry, Folder, Options as FolderOptions};
pub use form::form;
pub use pointer::child as child_pointer;
pub use problem::{ConfigError, Problem};
pub use projection::{Projection, ProjectionError};
pub use refcheck::RefChecker;
pub use refs::{Ref, RefKind, refs};
pub use resolve::{ResolveError, Resolver, SecretError, SecretSource, Used};
pub use schema::{Decode, Rule, Schema, SchemaError};
pub use skip::{Skip, Skipped};
pub use view::{FileView, problem_view};
pub use walk::{Locator, Mark, YamlFile, read_yaml};
pub use watch::{FolderWatch, watch_dir};
pub use yaml::{
    Doc, EditError, Kind, Node, RenderOptions, Style, SyntaxError, edit_yaml, render, same_value,
};

/// The size cap of one config file, refused on read and write.
pub const MAX_FILE_BYTES: usize = 1 << 20;

/// Identifies a file's text for conflict checks; empty for no file.
pub fn text_hash(text: &[u8]) -> String {
    if text.is_empty() {
        return String::new();
    }
    kira_base::digest::sha256_hex(text)
}
