//! A header tip under its title: the column's facts, what its type means, and its comment.

use std::collections::HashMap;

use gpui::{App, SharedString};
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::overlay::tooltip::Attribute;
use kira_wire::model::{ColumnMeta, ObjectMeta};

use super::DataView;
use crate::view::{say, type_text};

fn tip(meta: &ObjectMeta, column: &ColumnMeta, generated: bool, cx: &App) -> Attribute {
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
    let note = column
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|comment| !comment.is_empty())
        .map(|comment| {
            let label = say(common::COMMENT_LABEL, cx);
            (label, SharedString::from(comment.to_owned()))
        });
    Attribute {
        meta: None,
        tags,
        body: type_text(&column.data_type, cx).map(Into::into),
        note,
    }
}

impl DataView {
    /// By column name. A column the description does not cover gets its type's meaning only.
    pub(super) fn column_tips(&self, cx: &App) -> HashMap<String, Attribute> {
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
                let tip = described.or_else(|| {
                    type_text(&column.data_type, cx).map(|body| Attribute {
                        body: Some(body.into()),
                        ..Attribute::default()
                    })
                })?;
                Some((column.name.clone(), tip))
            })
            .collect()
    }
}
