//! The check of one file's text against what its readers expect.

use std::marker::PhantomData;

use boon::{Compiler, ErrorKind, SchemaIndex, Schemas, ValidationError};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::Problem;
use crate::docs::DocModel;
use crate::pointer::{child, field_name, under};
use crate::problem::Message;
use crate::refcheck::RefChecker;
use crate::skip::{Skip, Skipped};
use crate::walk::{Locator, walk};
use crate::yaml::format_number;

/// Parses and validates one file.
pub trait Decode<T>: Send + Sync {
    fn decode(&self, file: &str, text: &[u8]) -> Result<T, Problem>;
}

impl<T, F> Decode<T> for F
where
    F: Fn(&str, &[u8]) -> Result<T, Problem> + Send + Sync,
{
    fn decode(&self, file: &str, text: &[u8]) -> Result<T, Problem> {
        self(file, text)
    }
}

type Check<T> = Box<dyn Fn(&T, &Locator) -> Option<Problem> + Send + Sync>;

/// A check the schema cannot express. Its text renders into `AGENTS.md`, so a rule cannot exist
/// without its doc line. A problem with line 0 takes the line of its path.
pub struct Rule<T> {
    pub doc: &'static str,
    pub check: Check<T>,
}

#[derive(Debug)]
pub struct SchemaError(String);

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "configfs: schema: {}", self.0)
    }
}

impl std::error::Error for SchemaError {}

/// A [`Decode`] from a JSON schema: every problem points at the line of the offending field and
/// never repeats its value.
pub struct Schema<T> {
    schemas: Schemas,
    index: SchemaIndex,
    refs: RefChecker,
    rules: Vec<Rule<T>>,
    skip: Option<Skip>,
    model: DocModel,
    item: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Schema<T> {
    pub fn new(schema: &[u8], rules: Vec<Rule<T>>) -> Result<Self, SchemaError> {
        if rules.iter().any(|r| r.doc.is_empty()) {
            return Err(SchemaError("rule needs a doc line".to_owned()));
        }
        let fail = |error: &dyn std::fmt::Display| SchemaError(error.to_string());
        let json: Json = serde_json::from_slice(schema).map_err(|e| fail(&e))?;
        let mut schemas = Schemas::new();
        let mut compiler = Compiler::new();
        compiler
            .add_resource("schema.json", json.clone())
            .map_err(|e| fail(&e))?;
        let index = compiler
            .compile("schema.json", &mut schemas)
            .map_err(|e| fail(&e))?;
        let docs = rules.iter().map(|r| r.doc.to_owned()).collect();
        let model = DocModel::from_schema(&json, docs);
        Ok(Self {
            schemas,
            index,
            refs: RefChecker::new(json),
            rules,
            skip: None,
            model,
            item: PhantomData,
        })
    }

    /// Drops bad list items as `skip` allows.
    #[must_use]
    pub fn skipping(mut self, skip: Skip) -> Self {
        self.skip = Some(skip);
        self
    }

    /// The options and rules for `AGENTS.md`; the module adds its own facts.
    pub fn model(&self) -> &DocModel {
        &self.model
    }

    /// The file's value and what was dropped from it. On a whole-file problem the drops before it
    /// stay listed.
    pub fn decode_skipping(&self, text: &[u8]) -> (Result<T, Problem>, Vec<Skipped>) {
        let mut skipped = Vec::new();
        let (mut value, at) = match walk(text) {
            Ok(walked) => walked,
            Err(problem) => return (Err(problem), skipped),
        };
        loop {
            let problem = match self.check(&value, &at) {
                Ok(out) => return (Ok(out), skipped),
                Err(problem) => problem,
            };
            if !self.drop_item(&mut value, &mut skipped, &problem) {
                return (Err(problem), skipped);
            }
        }
    }

    fn drop_item(&self, value: &mut Json, skipped: &mut Vec<Skipped>, problem: &Problem) -> bool {
        let Some(skip) = &self.skip else {
            return false;
        };
        let Some(pointer) = (skip.element)(&problem.path) else {
            return false;
        };
        if skipped.len() >= skip.max || skipped.iter().any(|s| under(&pointer, &s.pointer)) {
            return false;
        }
        let stand_in = (skip.stand_in)(value, skipped.len());
        let Some(slot) = value.pointer_mut(&pointer) else {
            return false;
        };
        let dropped = std::mem::replace(slot, stand_in);
        skipped.push(Skipped {
            pointer,
            value: dropped,
            problem: problem.clone(),
        });
        true
    }

    /// Schema, references, strict decode, rules.
    fn check(&self, value: &Json, at: &Locator) -> Result<T, Problem> {
        self.validate(value, at)?;
        self.refs.check(value, at)?;
        let invalid = || {
            Message::Invalid {
                field: &field_name(""),
            }
            .problem()
        };
        let mut unknown = false;
        let out: T =
            serde_ignored::deserialize(value, |_| unknown = true).map_err(|_| invalid())?;
        if unknown {
            return Err(invalid());
        }
        for rule in &self.rules {
            if let Some(mut problem) = (rule.check)(&out, at) {
                if problem.line == 0 {
                    (problem.line, problem.col) = at.at(&problem.path);
                }
                return Err(problem);
            }
        }
        Ok(out)
    }

    /// Of several errors the one on the earliest line, ties in the schema's order.
    fn validate(&self, value: &Json, at: &Locator) -> Result<(), Problem> {
        let Err(error) = self.schemas.validate(value, self.index) else {
            return Ok(());
        };
        let mut found = Vec::new();
        leaves(&error, at, &mut found);
        found.sort_by_key(|p| p.line);
        Err(found.into_iter().next().unwrap_or_else(|| {
            Message::Invalid {
                field: &field_name(""),
            }
            .problem()
        }))
    }
}

impl<T: DeserializeOwned> Decode<T> for Schema<T> {
    fn decode(&self, _file: &str, text: &[u8]) -> Result<T, Problem> {
        self.decode_skipping(text).0
    }
}

fn leaves(error: &ValidationError<'_, '_>, at: &Locator, out: &mut Vec<Problem>) {
    if error.causes.is_empty() {
        problems(error, at, out);
        return;
    }
    for cause in &error.causes {
        leaves(cause, at, out);
    }
}

fn problems(error: &ValidationError<'_, '_>, at: &Locator, out: &mut Vec<Problem>) {
    let pointer = error.instance_location.to_string();
    let field = field_name(&pointer);
    let mut add = |place: &str, path: &str, message: &Message<'_>| {
        let (line, col) = at.at(place);
        out.push(Problem {
            line,
            col,
            path: path.to_owned(),
            message: message.text(),
        });
    };
    match &error.kind {
        ErrorKind::Required { want } => {
            if let Some(missing) = want.first() {
                let path = child(&pointer, missing);
                add(
                    &pointer,
                    &path,
                    &Message::Required {
                        field: &field_name(&path),
                    },
                );
            }
        }
        ErrorKind::AdditionalProperties { got } => {
            for key in got {
                let path = child(&pointer, key);
                add(
                    &path,
                    &path,
                    &Message::Additional {
                        field: &field_name(&path),
                    },
                );
            }
        }
        ErrorKind::Type { want, .. } => {
            let want = want
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(" or ");
            add(
                &pointer,
                &pointer,
                &Message::Type {
                    field: &field,
                    want: &want,
                },
            );
        }
        ErrorKind::Enum { want } => {
            let allowed = want.iter().map(go_json).collect::<Vec<_>>().join(", ");
            add(
                &pointer,
                &pointer,
                &Message::Enum {
                    field: &field,
                    allowed: &allowed,
                },
            );
        }
        ErrorKind::Minimum { want, .. } => add(
            &pointer,
            &pointer,
            &Message::Min {
                field: &field,
                limit: &limit(want),
            },
        ),
        ErrorKind::Maximum { want, .. } => add(
            &pointer,
            &pointer,
            &Message::Max {
                field: &field,
                limit: &limit(want),
            },
        ),
        ErrorKind::MinLength { want, .. } => add(
            &pointer,
            &pointer,
            &Message::MinLength {
                field: &field,
                limit: *want,
            },
        ),
        ErrorKind::MaxLength { want, .. } => add(
            &pointer,
            &pointer,
            &Message::MaxLength {
                field: &field,
                limit: *want,
            },
        ),
        ErrorKind::MinItems { want, .. } => add(
            &pointer,
            &pointer,
            &Message::MinItems {
                field: &field,
                limit: *want,
            },
        ),
        ErrorKind::MaxItems { want, .. } => add(
            &pointer,
            &pointer,
            &Message::MaxItems {
                field: &field,
                limit: *want,
            },
        ),
        ErrorKind::Pattern { .. } => {
            add(&pointer, &pointer, &Message::Pattern { field: &field });
        }
        _ => add(&pointer, &pointer, &Message::Invalid { field: &field }),
    }
}

/// A bound as a message shows it: at most four decimals.
fn limit(number: &serde_json::Number) -> String {
    if number.is_i64() || number.is_u64() {
        return number.to_string();
    }
    let text = format!("{:.4}", number.as_f64().unwrap_or(0.0));
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `value` as Go's `json.Marshal` writes it.
pub(crate) fn go_json(value: &Json) -> String {
    match value {
        Json::Number(number) if number.is_f64() => format_number(number.as_f64().unwrap_or(0.0)),
        Json::Array(items) => {
            let items: Vec<_> = items.iter().map(go_json).collect();
            format!("[{}]", items.join(","))
        }
        Json::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let entries: Vec<_> = entries
                .into_iter()
                .map(|(k, v)| format!("{}:{}", go_json(&Json::String(k.clone())), go_json(v)))
                .collect();
            format!("{{{}}}", entries.join(","))
        }
        _ => value
            .to_string()
            .replace('&', "\\u0026")
            .replace('<', "\\u003c")
            .replace('>', "\\u003e"),
    }
}

#[cfg(test)]
mod tests;
