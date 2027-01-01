//! The reference rules a schema marks on its string fields.

use serde_json::Value as Json;

use crate::Problem;
use crate::pointer::{child, field_name};
use crate::problem::Message;
use crate::refs::{SECRET_SYNTAX, refs, whole_secret};
use crate::walk::Locator;

/// Holds the schema `x-kira-secret` and `x-kira-ref` are read from.
pub struct RefChecker {
    root: Json,
}

impl RefChecker {
    pub fn new(schema: Json) -> Self {
        Self { root: schema }
    }

    pub fn schema(&self) -> &Json {
        &self.root
    }

    /// `schema` with its `#/$defs/` references followed.
    pub(crate) fn follow<'a>(&'a self, mut schema: &'a Json) -> &'a Json {
        for _ in 0..8 {
            let next = schema
                .get("$ref")
                .and_then(Json::as_str)
                .and_then(|r| r.strip_prefix("#/$defs/"))
                .and_then(|name| self.root.get("$defs")?.get(name));
            match next {
                Some(next) if next.is_object() => schema = next,
                _ => break,
            }
        }
        schema
    }

    /// The first field of `value` that breaks its reference rule.
    pub fn check(&self, value: &Json, at: &Locator) -> Result<(), Problem> {
        self.field(&self.root, value, "", at)
    }

    fn field(
        &self,
        schema: &Json,
        value: &Json,
        pointer: &str,
        at: &Locator,
    ) -> Result<(), Problem> {
        let schema = self.follow(schema);
        match value {
            Json::String(text) => return self.string(schema, text, pointer, at),
            Json::Object(map) => {
                let extra = schema.get("additionalProperties").filter(|s| s.is_object());
                let mut keys: Vec<_> = map.iter().collect();
                keys.sort_by(|a, b| a.0.cmp(b.0));
                for (key, value) in keys {
                    let sub = schema
                        .get("properties")
                        .and_then(|p| p.get(key))
                        .filter(|s| s.is_object())
                        .or(extra);
                    if let Some(sub) = sub {
                        self.field(sub, value, &child(pointer, key), at)?;
                    }
                }
            }
            Json::Array(items) => {
                if let Some(sub) = schema.get("items").filter(|s| s.is_object()) {
                    for (i, item) in items.iter().enumerate() {
                        self.field(sub, item, &format!("{pointer}/{i}"), at)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn string(
        &self,
        schema: &Json,
        text: &str,
        pointer: &str,
        at: &Locator,
    ) -> Result<(), Problem> {
        let marked = |key: &str| schema.get(key).and_then(Json::as_bool).unwrap_or(false);
        let mut problem = if marked("x-kira-secret") {
            if whole_secret(text) {
                return Ok(());
            }
            Message::RefSecretLiteral {
                field: &field_name(pointer),
                syntax: SECRET_SYNTAX,
            }
            .problem()
        } else if marked("x-kira-ref") {
            match refs(text) {
                Ok(_) => return Ok(()),
                Err(problem) => problem,
            }
        } else {
            return Ok(());
        };
        pointer.clone_into(&mut problem.path);
        (problem.line, problem.col) = at.at(pointer);
        Err(problem)
    }
}
