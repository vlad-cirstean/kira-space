//! What the fields and editors of a request know about `{{variables}}`: completion, tints, hover.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Entity, SharedString};
use gpui_component::input::TextareaState;
use kira_core::text::t;
use kira_editor::{
    Completion, CompletionKind, CompletionSource, Completions, Hover, HoverSource, Tints,
};
use kira_i18n::collate::natural_cmp;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::dynamic::{FAKE_NAMES, is_catalogued};
use kira_studio::api::grpc::{REQUEST_METADATA, metadata_value_completions};
use kira_studio::api::headers::{REQUEST_HEADERS, value_completions};
use kira_studio::api::reference::{ReferenceKind, Transform, classify, parse_reference, spans};
use kira_studio::api::template::{Values, apply_pipeline};
use kira_ui::forms::{Offer, Offers, SuggestSource, Tint, narrow};
use kira_wire::environments::EffectiveVariable;

const HOVER_VALUE_MAX: usize = 200;
/// The variables the request reads, shared by every field of its view.
#[derive(Default)]
pub(crate) struct Scope {
    pub values: Values,
    /// Variable name to the file kind that defines it.
    sources: HashMap<String, String>,
}

pub(crate) type SharedScope = Rc<RefCell<Scope>>;

impl Scope {
    pub(crate) fn set(&mut self, rows: &[EffectiveVariable]) {
        *self = Self::default();
        for row in rows {
            if row.is_secret {
                self.values.secrets.insert(row.name.clone());
            } else {
                self.values
                    .plain
                    .insert(row.name.clone(), row.value.clone());
            }
            self.sources.insert(row.name.clone(), row.source.clone());
        }
    }

    fn kind(&self, name: &str) -> ReferenceKind {
        classify(
            name,
            self.values.plain.contains_key(name),
            self.values.secrets.contains(name),
        )
    }

    /// The names a list offers inside `{{`: variables and secrets, then the generators.
    fn names(&self, cx: &App) -> Vec<(String, String)> {
        let mut names: Vec<(String, String)> = self
            .values
            .plain
            .keys()
            .map(|n| {
                (
                    n.clone(),
                    t(cx, studio::API_VARIABLE_COMPLETION_VARIABLE_LABEL, &[]),
                )
            })
            .chain(
                self.values
                    .secrets
                    .iter()
                    .map(|n| (n.clone(), t(cx, common::SECRET_LABEL, &[]))),
            )
            .collect();
        names.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let dynamic = t(cx, studio::API_VARIABLE_COMPLETION_DYNAMIC_LABEL, &[]);
        names.extend(
            FAKE_NAMES
                .iter()
                .map(|n| ((*n).to_owned(), dynamic.clone())),
        );
        names
    }

    /// One tint per `{{reference}}` of `text`, marked by what it resolves to.
    fn tints(&self, text: &str) -> Vec<Tint> {
        spans(text)
            .into_iter()
            .filter_map(|span| {
                let parsed = span.reference?;
                let resolved = |part| Tint::variable(span.range.clone(), part);
                Some(match self.kind(&parsed.name) {
                    ReferenceKind::Resolved => resolved("editor-var"),
                    ReferenceKind::Deferred => resolved("editor-var-secret"),
                    ReferenceKind::Dynamic if is_catalogued(&parsed.name) => resolved("editor-var"),
                    _ => Tint::unknown(span.range.clone()),
                })
            })
            .collect()
    }

    fn lines(&self, inner: &str, cx: &App) -> Vec<String> {
        let parsed = parse_reference(inner);
        let chain = (!parsed.pipeline.is_empty()).then(|| {
            parsed
                .pipeline
                .iter()
                .map(|t| format!("→ {}", t.name()))
                .collect::<Vec<_>>()
                .join(" ")
        });
        let say = |m: Message| t(cx, m, &[]);
        let mut lines = match self.kind(&parsed.name) {
            ReferenceKind::Resolved => {
                let raw = self.values.plain.get(&parsed.name).cloned();
                let value = raw
                    .and_then(|v| apply_pipeline(&parsed.pipeline, &v))
                    .unwrap_or_default();
                let mut value: String = value.chars().take(HOVER_VALUE_MAX + 1).collect();
                if value.chars().count() > HOVER_VALUE_MAX {
                    value = value.chars().take(HOVER_VALUE_MAX).collect::<String>() + "…";
                }
                let from_collection = self
                    .sources
                    .get(&parsed.name)
                    .is_some_and(|s| s == "collection");
                let source = if from_collection {
                    studio::API_HOVER_COLLECTION_VARIABLE_LABEL
                } else {
                    studio::API_HOVER_ENVIRONMENT_VARIABLE_LABEL
                };
                vec![value, say(source)]
            }
            ReferenceKind::Deferred if parsed.pipeline.is_empty() => {
                vec![say(studio::API_HOVER_SECRET_HINT)]
            }
            ReferenceKind::Deferred => {
                let names: Vec<&str> = parsed.pipeline.iter().map(|t| t.name()).collect();
                vec![t(
                    cx,
                    studio::API_HOVER_SECRET_PIPED_HINT,
                    &[("transforms", names.join(", ").into())],
                )]
            }
            ReferenceKind::Dynamic if is_catalogued(&parsed.name) => {
                vec![say(studio::API_HOVER_DYNAMIC_HINT)]
            }
            ReferenceKind::Dynamic => vec![say(studio::API_HOVER_UNKNOWN_DYNAMIC_HINT)],
            ReferenceKind::Unknown if parsed.name.contains('|') => {
                let mut segments = parsed.name.split('|').map(str::trim);
                let first = segments.next().unwrap_or_default();
                let rest: Vec<&str> = segments.collect();
                let bad = rest
                    .iter()
                    .find(|s| Transform::parse(s).is_none())
                    .copied()
                    .or_else(|| (!first.is_empty()).then(|| rest.last().copied()).flatten())
                    .unwrap_or_default();
                let all: Vec<&str> = Transform::ALL.iter().map(|t| t.name()).collect();
                vec![t(
                    cx,
                    studio::API_HOVER_BAD_TRANSFORM_HINT,
                    &[("name", bad.into()), ("transforms", all.join(", ").into())],
                )]
            }
            ReferenceKind::Unknown => vec![say(studio::API_HOVER_UNDEFINED_HINT)],
        };
        lines.extend(chain);
        lines
    }

    /// The word being typed inside an unclosed `{{`: its start, and whether it follows a `|`.
    fn word(text: &str, caret: usize) -> Option<(usize, bool)> {
        let before = text.get(..caret)?;
        let open = before.rfind("{{")?;
        let inner = &before[open + 2..];
        if inner.contains("}}") {
            return None;
        }
        let (start, piped) = inner
            .rfind('|')
            .map_or((open + 2, false), |at| (open + 2 + at + 1, true));
        let skipped = before[start..].len() - before[start..].trim_start().len();
        Some((start + skipped, piped))
    }

    fn transforms(cx: &App) -> Vec<(String, String)> {
        Transform::ALL
            .iter()
            .map(|transform| {
                let label = match transform.name() {
                    "base64" => studio::API_VARIABLE_COMPLETION_BASE64_LABEL,
                    "base64decode" => studio::API_VARIABLE_COMPLETION_BASE64DECODE_LABEL,
                    "upper" => studio::API_VARIABLE_COMPLETION_UPPER_LABEL,
                    "lower" => studio::API_VARIABLE_COMPLETION_LOWER_LABEL,
                    "urldecode" => studio::API_VARIABLE_COMPLETION_URLDECODE_LABEL,
                    _ => studio::API_VARIABLE_COMPLETION_URLENCODE_LABEL,
                };
                (transform.name().to_owned(), t(cx, label, &[]))
            })
            .collect()
    }

    /// The names completing the word at `caret`, ranked; `None` outside a reference.
    fn inside(&self, text: &str, caret: usize, cx: &App) -> Option<Offers> {
        let (from, piped) = Self::word(text, caret)?;
        let all = if piped {
            Self::transforms(cx)
        } else {
            self.names(cx)
        };
        let offers = all
            .into_iter()
            .map(|(name, detail)| Offer {
                detail: Some(detail.into()),
                ..Offer::new(name)
            })
            .collect();
        let word = &text[from..caret];
        let offers = narrow(offers, word, word.is_empty());
        Some(Offers {
            from,
            to: caret,
            offers,
        })
    }
}

/// What a field offers outside a `{{reference}}`.
#[derive(Clone)]
pub(crate) enum Extra {
    None,
    HeaderName,
    /// The values the header named by this row takes.
    HeaderValue(Entity<TextareaState>),
    MetadataName,
    MetadataValue(Entity<TextareaState>),
}

/// Every word of each space-separated group, detailed with the group.
fn grouped(groups: &[(&'static str, &'static str)]) -> Vec<Offer> {
    groups
        .iter()
        .flat_map(|(group, names)| {
            names.split(' ').map(|name| Offer {
                detail: Some(SharedString::new_static(group)),
                ..Offer::new(name)
            })
        })
        .collect()
}

pub(crate) struct FieldSource {
    pub scope: SharedScope,
    pub extra: Extra,
}

impl SuggestSource for FieldSource {
    fn offers(&self, text: &str, caret: usize, all: bool, cx: &mut App) -> Option<Offers> {
        if let Some(found) = self.scope.borrow().inside(text, caret, cx) {
            return Some(found);
        }
        // Outside a reference the field is one name or value, wherever the caret stands.
        let word = text.trim();
        let offers: Vec<Offer> = match &self.extra {
            Extra::None => return None,
            Extra::HeaderName => grouped(&REQUEST_HEADERS),
            Extra::HeaderValue(name) => {
                let name = name.read(cx).value();
                value_completions(name.trim())
                    .into_iter()
                    .map(Offer::new)
                    .collect()
            }
            Extra::MetadataName => grouped(&REQUEST_METADATA),
            Extra::MetadataValue(name) => {
                let name = name.read(cx).value();
                metadata_value_completions(&name)
                    .iter()
                    .map(|v| Offer::new(*v))
                    .collect()
            }
        };
        let offers = narrow(offers, word, all && word.is_empty());
        Some(Offers {
            from: 0,
            to: text.len(),
            offers,
        })
    }

    fn tints(&self, text: &str, _: &App) -> Vec<Tint> {
        self.scope.borrow().tints(text)
    }

    fn hover(&self, text: &str, offset: usize, cx: &App) -> Option<Vec<SharedString>> {
        let (_, inner) = reference_at(text, offset)?;
        Some(
            self.scope
                .borrow()
                .lines(inner, cx)
                .into_iter()
                .map(Into::into)
                .collect(),
        )
    }
}

/// The `{{…}}` under `offset`: its bytes and the trimmed name inside.
fn reference_at(text: &str, offset: usize) -> Option<(Range<usize>, &str)> {
    let span = spans(text)
        .into_iter()
        .find(|s| s.reference.is_some() && s.range.contains(&offset))?;
    let inner = text[span.range.start + 2..span.range.end - 2].trim();
    Some((span.range, inner))
}

/// The same names, tints and hover in a body editor.
pub(crate) struct BodySource {
    scope: SharedScope,
    names: Vec<(String, String)>,
    transforms: Vec<(String, String)>,
}

impl BodySource {
    pub(crate) fn new(scope: &SharedScope, cx: &App) -> Self {
        Self {
            scope: scope.clone(),
            names: scope.borrow().names(cx),
            transforms: Scope::transforms(cx),
        }
    }
}

impl BodySource {
    pub(crate) fn tints(scope: SharedScope) -> Tints {
        Rc::new(move |text| scope.borrow().tints(text))
    }
}

impl HoverSource for BodySource {
    fn hover(&self, text: &str, offset: usize, cx: &App) -> Option<Hover> {
        let (range, inner) = reference_at(text, offset)?;
        Some(Hover {
            lines: self.scope.borrow().lines(inner, cx),
            range,
            value: None,
        })
    }
}

impl CompletionSource for BodySource {
    fn complete(&self, text: &str, offset: usize, _: bool) -> Option<Completions> {
        let (from, piped) = Scope::word(text, offset)?;
        let all = if piped { &self.transforms } else { &self.names };
        let word = text[from..offset].to_lowercase();
        let options: Vec<Completion> = all
            .iter()
            .filter(|(name, _)| {
                let name = name.to_lowercase();
                name != word && name.contains(&word)
            })
            .map(|(name, detail)| Completion {
                label: name.clone(),
                insert: None,
                detail: Some(detail.clone()),
                kind: Some(CompletionKind::Variable),
                boost: 0,
                snippet: false,
            })
            .collect();
        (!options.is_empty()).then_some(Completions {
            from,
            options,
            incomplete: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn a_hyphenated_header_name_is_completed_as_one_word(cx: &mut TestAppContext) {
        let source = FieldSource {
            scope: SharedScope::default(),
            extra: Extra::HeaderName,
        };
        let offers = cx
            .update(|cx| source.offers("Content-T", 9, false, cx))
            .unwrap();
        // From the start of the field: replacing only `T` would write `Content-Content-Type`.
        assert_eq!(offers.from, 0);
        let labels: Vec<_> = offers.offers.iter().map(|o| o.label.as_ref()).collect();
        assert_eq!(labels.first(), Some(&"Content-Type"));

        // The caret mid-name and spaces around it: the whole field is still the word.
        let offers = cx
            .update(|cx| source.offers(" Content-T ", 4, false, cx))
            .unwrap();
        assert_eq!((offers.from, offers.to), (0, 11));
        assert_eq!(offers.offers[0].label.as_ref(), "Content-Type");
    }
}
