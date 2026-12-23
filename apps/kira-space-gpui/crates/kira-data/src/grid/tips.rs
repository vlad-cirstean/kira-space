//! The second line of a header tip: the column's facts, what its type means, and its comment.

use std::collections::HashMap;

use gpui::{App, SharedString};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::glossary::{Described, describe};
use kira_wire::model::{ColumnMeta, ObjectMeta};

use super::DataView;
use crate::view::{say, say_with};

fn type_text(data_type: &str, cx: &App) -> Option<String> {
    Some(match describe(data_type)? {
        Described::Type(message) => say(message, cx).to_string(),
        Described::Array {
            element,
            of: Some(of),
        } => {
            let description = say(of, cx);
            let args = [
                ("element", Arg::from(element.as_str())),
                ("description", Arg::from(description.trim_end_matches('.'))),
            ];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_WITH_DESCRIPTION, &args, cx)
        }
        Described::Array { element, of: None } => {
            let args = [("element", Arg::from(element.as_str()))];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_DESCRIPTION, &args, cx)
        }
    })
}

fn tip(meta: &ObjectMeta, column: &ColumnMeta, generated: bool, cx: &App) -> String {
    let foreign = meta
        .foreign_keys
        .iter()
        .any(|k| k.columns.contains(&column.name));
    let mut tags = Vec::new();
    if column.is_primary_key {
        tags.push(say(studio::DEFINITION_PRIMARY_KEY_LABEL, cx));
    } else if foreign {
        tags.push(say(studio::DEFINITION_FOREIGN_KEY_LABEL, cx));
    }
    tags.push(say(
        if column.nullable {
            studio::DEFINITION_NULLABLE_LABEL
        } else {
            studio::DEFINITION_NOT_NULL_LABEL
        },
        cx,
    ));
    if generated {
        tags.push(say(studio::CELL_EDITOR_READ_ONLY_GENERATED_LABEL, cx));
    }
    let mut lines = vec![
        tags.iter()
            .map(SharedString::as_ref)
            .collect::<Vec<_>>()
            .join(" · "),
    ];
    lines.extend(type_text(&column.data_type, cx));
    if let Some(comment) = column.comment.as_deref().map(str::trim)
        && !comment.is_empty()
    {
        lines.push(format!("{}: {comment}", say(common::COMMENT_LABEL, cx)));
    }
    lines.join("\n")
}

impl DataView {
    /// By column name. A column the description does not cover gets its type's meaning only.
    pub(super) fn column_tips(&self, cx: &App) -> HashMap<String, SharedString> {
        let Some(rows) = &self.rows else {
            return HashMap::new();
        };
        rows.page()
            .columns
            .iter()
            .filter_map(|column| {
                let described = self.meta.as_ref().and_then(|meta| {
                    let found = meta.columns.iter().find(|c| c.name == column.name)?;
                    Some(tip(meta, found, column.generated, cx))
                });
                let text = described.or_else(|| type_text(&column.data_type, cx))?;
                Some((column.name.clone(), text.into()))
            })
            .collect()
    }
}
