//! YAML as this app reads, writes and edits it. The only reader of `granit_parser`.

mod edit;
mod render;
mod scalar;
mod tree;
mod value;

pub use edit::{EditError, edit_yaml};
pub use render::RenderOptions;
pub use tree::{Kind, Node, Style, SyntaxError};
pub(crate) use value::Value;

use edit::Step;
use tree::Tree;

/// One document; its text is the source of truth and every edit changes only what it must.
pub struct Doc {
    text: String,
    tree: Tree,
}

impl Doc {
    pub fn parse(text: &str) -> Result<Self, SyntaxError> {
        Ok(Self {
            tree: tree::parse(text)?,
            text: text.to_owned(),
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// `None` for a document with no content.
    pub fn root(&self) -> Option<&Node> {
        self.tree.root.as_ref()
    }

    /// Sets the value at `path`, creating missing mappings.
    pub fn set(&mut self, path: &[String], value: &serde_json::Value) -> Result<(), EditError> {
        self.apply(path, Step::Set(Value::sorted(value)))
    }

    /// [`Self::set`] with the keys of `value` in the order it serializes them, for an entry a
    /// person reads: a name first.
    pub fn set_in_order<T: serde::Serialize + ?Sized>(
        &mut self,
        path: &[String],
        value: &T,
    ) -> Result<(), EditError> {
        let value = Value::of(value).map_err(|_| EditError::Mismatch)?;
        self.apply(path, Step::Set(value))
    }

    /// Removes the key at `path` and the parents it leaves empty and uncommented.
    pub fn unset(&mut self, path: &[String]) -> Result<(), EditError> {
        self.apply(path, Step::Unset)
    }

    /// Adds `value` to the end of the list at `path`, creating it when missing.
    pub fn append(&mut self, path: &[String], value: &serde_json::Value) -> Result<(), EditError> {
        self.apply(path, Step::Append(Value::sorted(value)))
    }
}

/// Equal as data: neither key order nor how a number is typed counts.
pub fn same_value(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    Value::sorted(a).same(&Value::sorted(b))
}

/// `value` as a YAML document; a struct keeps its fields' order and a map is sorted by key.
pub fn render<T: serde::Serialize + ?Sized>(
    value: &T,
    options: &RenderOptions<'_>,
) -> serde_json::Result<String> {
    Ok(render::render(&Value::of(value)?, options))
}

#[cfg(test)]
mod tests;
