//! One console's language, as the editor's completion, hover and lint sources.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::App;
use kira_editor::{
    Completion, CompletionKind, CompletionSource, Completions, Diagnostic, Diagnostics, Hover,
    HoverSource, Severity,
};
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator};
use kira_studio::sql::{
    CandidateKind, Candidates, DdlColumn, DdlSchema, DdlTable, Formatted, Problem, Reason,
    SqlDialect, SqlHover, ddl_problems, format_script, format_sql, keyword_completion,
    lexical_problems, sql_completion, sql_hover,
};
use kira_wire::model::RelationColumns;

use super::{mongo, redis};

/// The cached columns in the DDL model, for a connection with no DDL document.
pub fn ddl_from_columns(relations: &[RelationColumns]) -> DdlSchema {
    let tables = relations
        .iter()
        .map(|relation| DdlTable {
            name: relation.name.clone(),
            schema: None,
            is_view: relation.kind != "table",
            columns: relation
                .columns
                .iter()
                .map(|c| DdlColumn {
                    name: c.name.clone(),
                    data_type: c.data_type.clone(),
                    primary_key: c.is_primary_key,
                    not_null: !c.nullable,
                    description: c.comment.clone(),
                    ..DdlColumn::default()
                })
                .collect(),
        })
        .collect();
    DdlSchema { tables }
}

/// What the tree and the field sample know of a Mongo database.
#[derive(Default)]
pub struct MongoNames {
    pub collections: Vec<String>,
    /// Sampled field names by collection.
    pub fields: HashMap<String, Vec<String>>,
}

pub enum ConsoleLanguage {
    Sql {
        dialect: SqlDialect,
        /// The DDL document's tables, else the cached columns.
        schema: Rc<DdlSchema>,
        /// Table names from the tree.
        relations: Vec<String>,
    },
    /// A DDL draft: the dialect's own words.
    SqlKeywords(SqlDialect),
    Mongo(MongoNames),
    Redis,
}

/// A console's sources share one of these.
pub struct ConsoleService {
    language: ConsoleLanguage,
    text: Rc<Translator>,
}

impl ConsoleLanguage {
    pub fn service(self, text: Rc<Translator>) -> Rc<ConsoleService> {
        Rc::new(ConsoleService {
            language: self,
            text,
        })
    }
}

fn offered(found: Candidates) -> Completions {
    let options = found
        .options
        .into_iter()
        .map(|c| Completion {
            label: c.label,
            insert: c.insert,
            detail: c.detail,
            kind: Some(match c.kind {
                CandidateKind::Table => CompletionKind::Class,
                CandidateKind::Column => CompletionKind::Property,
                CandidateKind::Keyword => CompletionKind::Keyword,
            }),
            boost: c.boost,
            snippet: false,
        })
        .collect();
    Completions {
        from: found.from,
        options,
        incomplete: false,
    }
}

impl CompletionSource for ConsoleService {
    fn complete(&self, text: &str, offset: usize, explicit: bool) -> Option<Completions> {
        match &self.language {
            ConsoleLanguage::Sql {
                dialect,
                schema,
                relations,
            } => sql_completion(*dialect, schema, relations, text, offset, explicit).map(offered),
            ConsoleLanguage::SqlKeywords(dialect) => {
                keyword_completion(*dialect, text, offset, explicit).map(offered)
            }
            ConsoleLanguage::Mongo(names) => {
                mongo::completion(text, offset, &names.collections, |collection| {
                    names.fields.get(collection).cloned().unwrap_or_default()
                })
            }
            ConsoleLanguage::Redis => redis::completion(text, offset),
        }
    }
}

impl Diagnostics for ConsoleService {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        let problems: Vec<Problem> = match &self.language {
            ConsoleLanguage::Sql {
                dialect, schema, ..
            } => {
                let mut found = lexical_problems(text, &dialect.lex_options());
                found.extend(ddl_problems(*dialect, text, schema));
                found
            }
            ConsoleLanguage::Mongo(_) if text.trim().is_empty() => Vec::new(),
            ConsoleLanguage::Mongo(_) => mongo::problems(text),
            ConsoleLanguage::Redis => redis::problems(text),
            ConsoleLanguage::SqlKeywords(_) => Vec::new(),
        };
        problems
            .into_iter()
            .map(|p| Diagnostic {
                message: self.text.t(p.message, &p.params),
                severity: if p.warning {
                    Severity::Warning
                } else {
                    Severity::Error
                },
                range: p.range,
            })
            .collect()
    }
}

impl HoverSource for ConsoleService {
    fn hover(&self, text: &str, offset: usize, _: &App) -> Option<Hover> {
        let ConsoleLanguage::Sql {
            dialect, schema, ..
        } = &self.language
        else {
            return None;
        };
        Some(match sql_hover(*dialect, schema, text, offset)? {
            SqlHover::Column { range, lines } => Hover {
                range,
                lines,
                value: None,
            },
            SqlHover::Table {
                range,
                name,
                is_view,
                columns,
                more,
            } => {
                let title = if is_view {
                    self.text.t(
                        studio::CONSOLE_HOVER_VIEW_LABEL,
                        &[("name", name.as_str().into())],
                    )
                } else {
                    name
                };
                let mut lines = vec![title];
                lines.extend(columns.into_iter().map(|c| format!("  {c}")));
                if more > 0 {
                    let count = Arg::Count(more as i64);
                    let more = self.text.t(common::MORE_LABEL, &[("count", count)]);
                    lines.push(format!("  {more}"));
                }
                Hover {
                    range,
                    lines,
                    value: None,
                }
            }
        })
    }
}

/// What a console formats with: the language without its names, so it can leave the UI thread.
#[derive(Clone, Copy)]
pub(crate) enum Formatter {
    Sql(SqlDialect),
    Mongo,
}

impl Formatter {
    /// `None` for a console with no formatter.
    pub(crate) fn of(language: &ConsoleLanguage) -> Option<Self> {
        match language {
            ConsoleLanguage::Sql { dialect, .. } => Some(Self::Sql(*dialect)),
            ConsoleLanguage::Mongo(_) => Some(Self::Mongo),
            ConsoleLanguage::SqlKeywords(_) | ConsoleLanguage::Redis => None,
        }
    }

    pub(crate) fn run(self, text: &str) -> Formatted {
        match self {
            Self::Sql(dialect) => format_sql(text, dialect),
            Self::Mongo => format_script(
                text,
                &mongo::lex_options(),
                |statement: &str| -> Result<String, Reason> { mongo::format_statement(statement) },
            ),
        }
    }
}

#[cfg(test)]
mod tests;
