//! Whether a text may replace a default.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Display;

use kira_messages::messages::catalog::backend as messages;
use kira_messages::text::backend::{
    LlmPromptsBreaksBody, LlmPromptsMissingFragmentBody, LlmPromptsMissingVarBody,
    LlmPromptsParseBody, LlmPromptsRenderBody, LlmPromptsTooLongBody, LlmPromptsUnknownBody,
};
use kira_wire::llmprompts::Problem;

use crate::registry::{Entry, entries, entry};
use crate::template::{self, Failure, Set};

pub const MAX_TEXT_BYTES: usize = 32 << 10;

fn problem(id: &str, message: impl Display) -> Problem {
    Problem {
        id: id.to_owned(),
        message: message.to_string(),
        line: 0,
        col: 0,
    }
}

pub(crate) fn unknown(id: &str) -> Problem {
    problem(id, LlmPromptsUnknownBody { name: &id })
}

fn bare(cause: &str) -> &str {
    cause.strip_suffix('.').unwrap_or(cause)
}

/// A parse or run failure of the text of `entry`; a position inside an included text is no
/// position in it.
pub(crate) fn failure(entry: &Entry, set: Option<&Set>, failure: &Failure) -> Problem {
    let id = entry.id;
    match failure {
        Failure::Parse {
            id: at,
            line,
            cause,
        } => {
            let mut out = problem(
                id,
                LlmPromptsParseBody {
                    cause: &bare(cause),
                },
            );
            if at == id {
                out.line = i64::try_from(*line).unwrap_or_default();
            }
            out
        }
        Failure::Unknown { name } => {
            let cause = format!("template \"{name}\": no such prompt");
            problem(id, LlmPromptsParseBody { cause: &cause })
        }
        Failure::Run(error) => {
            let Some(set) = set else {
                let cause = error.to_string();
                return problem(
                    id,
                    LlmPromptsRenderBody {
                        cause: &bare(&cause),
                    },
                );
            };
            let place = set.place(entry.vars, error);
            let mut out = problem(
                id,
                LlmPromptsRenderBody {
                    cause: &bare(&place.cause),
                },
            );
            out.line = i64::try_from(place.line).unwrap_or_default();
            out.col = i64::try_from(place.col).unwrap_or_default();
            out
        }
    }
}

/// Checks `text` as the effective text of `id`; `texts` supplies every other entry.
pub fn validate_text(id: &str, text: &str, texts: &dyn Fn(&str) -> String) -> Vec<Problem> {
    let Some(entry) = entry(id) else {
        return vec![unknown(id)];
    };
    if text.is_empty() {
        return vec![problem(id, messages::LLM_PROMPTS_EMPTY_BODY.text())];
    }
    if text.len() > MAX_TEXT_BYTES {
        let max = MAX_TEXT_BYTES;
        return vec![problem(id, LlmPromptsTooLongBody { max: &max })];
    }
    if entry.is_literal() {
        return Vec::new();
    }
    let with = |x: &str| {
        if x == id { text.to_owned() } else { texts(x) }
    };
    let set = match Set::parse(entry.id, &with) {
        Ok(set) => set,
        Err(error) => return vec![failure(entry, None, &error)],
    };
    let mut out = Vec::new();
    let used = set.root_fields();
    for field in entry.vars.fields.iter().filter(|field| field.required) {
        if !used.contains(field.name) {
            let name = format!(".{}", field.name);
            out.push(problem(id, LlmPromptsMissingVarBody { name: &name }));
        }
    }
    let direct = set.root_includes();
    for fragment in entry.required_fragments {
        if !direct.contains(fragment) {
            out.push(problem(
                id,
                LlmPromptsMissingFragmentBody { name: fragment },
            ));
        }
    }
    match set.run(&template::data(entry.vars, &(entry.example)())) {
        Err(error) => out.push(failure(entry, Some(&set), &error.into())),
        Ok(rendered) if rendered.trim().is_empty() => {
            out.push(problem(id, messages::LLM_PROMPTS_RENDER_EMPTY_BODY.text()));
        }
        Ok(_) => {}
    }
    out
}

fn reaches(id: &str, texts: &dyn Fn(&str) -> String, targets: &HashSet<&str>) -> bool {
    let mut seen = HashSet::new();
    let mut queue = vec![id.to_owned()];
    while let Some(at) = queue.pop() {
        for include in template::direct_includes(&texts(&at)) {
            if targets.contains(include.as_str()) {
                return true;
            }
            if entry(&include).is_some() && seen.insert(include.clone()) {
                queue.push(include);
            }
        }
    }
    false
}

/// Checks new texts against `texts`, and every entry that includes a changed one: an edited
/// fragment must not break its includers.
pub fn validate_changes(
    changed: &BTreeMap<String, String>,
    texts: &dyn Fn(&str) -> String,
) -> Vec<Problem> {
    let merged = |id: &str| changed.get(id).cloned().unwrap_or_else(|| texts(id));
    let mut out = Vec::new();
    let mut targets = HashSet::new();
    for (id, text) in changed {
        let problems = validate_text(id, text, &merged);
        if problems.is_empty() {
            targets.insert(id.as_str());
        } else {
            out.extend(problems);
        }
    }
    if targets.is_empty() {
        return out;
    }
    for entry in entries() {
        if changed.contains_key(entry.id)
            || entry.is_literal()
            || !reaches(entry.id, &merged, &targets)
        {
            continue;
        }
        let Some(first) = validate_text(entry.id, &merged(entry.id), &merged)
            .into_iter()
            .next()
        else {
            continue;
        };
        // The first of the changed texts this entry includes, directly or not.
        let via = changed
            .keys()
            .find(|x| reaches(entry.id, &merged, &HashSet::from([x.as_str()])))
            .or_else(|| changed.keys().next());
        if let Some(via) = via {
            let (name, cause) = (entry.id, bare(&first.message));
            out.push(problem(
                via,
                LlmPromptsBreaksBody {
                    name: &name,
                    cause: &cause,
                },
            ));
        }
    }
    out
}
