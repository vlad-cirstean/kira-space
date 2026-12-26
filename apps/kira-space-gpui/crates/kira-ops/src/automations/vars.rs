//! The variables a command or prompt names: what a field offers, lights and explains, and what a
//! run gets for each without any input.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, SharedString};
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_ui::forms::{Offer, Offers, SuggestSource, Tint, rank};

/// What a run started from a task fills in.
pub(crate) const BUILTIN_VARS: [&str; 6] = ["task", "jira", "repo", "branch", "base", "worktree"];

const PARAM_ENV_PREFIX: &str = "KIRA_PARAM_";
const BUILTIN_ENV_PREFIX: &str = "KIRA_";

/// Distinct `{name}` placeholders, in order of first use.
pub(crate) fn vars_used(text: &str) -> Vec<&str> {
    let mut seen = Vec::new();
    for (open, _) in text.match_indices('{') {
        let rest = &text[open + 1..];
        let Some(end) = rest.find(|c: char| !is_ident(c)) else {
            continue;
        };
        let name = &rest[..end];
        let starts = name.chars().next().is_some_and(|c| !c.is_ascii_digit());
        if starts && rest[end..].starts_with('}') && !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen
}

pub(crate) fn uses_task_vars(names: &[&str]) -> bool {
    names.iter().any(|name| BUILTIN_VARS.contains(name))
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub(crate) fn param_env(name: &str) -> String {
    format!("{PARAM_ENV_PREFIX}{}", name.to_uppercase())
}

fn builtin_env(name: &str) -> String {
    format!("{BUILTIN_ENV_PREFIX}{}", name.to_uppercase())
}

/// One declared parameter, as the draft holds it.
pub(crate) struct Param {
    pub name: String,
    pub kind: String,
    pub secret: bool,
    pub default: Vec<String>,
}

/// What the script field knows about the body it edits.
#[derive(Default)]
pub(crate) struct ScriptVars {
    pub smart: bool,
    pub params: Vec<Param>,
    /// Secret params that have a saved value once the form is saved.
    pub saved: Vec<String>,
}

struct Reference<'a> {
    range: Range<usize>,
    /// The param or built-in it points at; `None` for an unknown env name.
    name: Option<String>,
    param: Option<&'a Param>,
}

impl ScriptVars {
    fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|p| p.name == name)
    }

    fn refs(&self, text: &str) -> Vec<Reference<'_>> {
        if self.smart {
            self.braces(text)
        } else {
            self.envs(text)
        }
    }

    /// `{name}` of a prompt; an unknown word stays literal.
    fn braces(&self, text: &str) -> Vec<Reference<'_>> {
        text.match_indices('{')
            .filter_map(|(at, _)| {
                let rest = &text[at + 1..];
                let end = rest.find(|c: char| !is_ident(c))?;
                let name = &rest[..end];
                let param = self.param(name);
                let known = param.is_some() || BUILTIN_VARS.contains(&name);
                (known && rest[end..].starts_with('}')).then(|| Reference {
                    range: at..at + end + 2,
                    name: Some(name.to_owned()),
                    param,
                })
            })
            .collect()
    }

    /// `$KIRA_X` and `${KIRA_X}` of a command.
    fn envs(&self, text: &str) -> Vec<Reference<'_>> {
        text.match_indices('$')
            .filter_map(|(at, _)| {
                let rest = &text[at + 1..];
                let braced = rest.starts_with('{');
                let rest = &rest[usize::from(braced)..];
                let end = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
                let env = &rest[..end];
                if !env.starts_with(BUILTIN_ENV_PREFIX) || (braced && !rest[end..].starts_with('}'))
                {
                    return None;
                }
                let range = at..at + 1 + end + 2 * usize::from(braced);
                if env.starts_with(PARAM_ENV_PREFIX) {
                    let param = self.params.iter().find(|p| param_env(&p.name) == env);
                    return Some(Reference {
                        range,
                        name: param.map(|p| p.name.clone()),
                        param,
                    });
                }
                let builtin = BUILTIN_VARS.iter().find(|v| builtin_env(v) == env)?;
                Some(Reference {
                    range,
                    name: Some((*builtin).to_owned()),
                    param: None,
                })
            })
            .collect()
    }

    /// Where the name being typed at `caret` starts: after `{` in a prompt, after `$` or `${` in a
    /// command.
    fn token(&self, text: &str, caret: usize) -> Option<usize> {
        let head = text.get(..caret)?;
        let from = head.rfind(|c: char| !is_ident(c)).map_or(0, |at| {
            at + head[at..].chars().next().map_or(1, char::len_utf8)
        });
        let lead = &head[..from];
        let open = if self.smart {
            lead.ends_with('{')
        } else {
            lead.ends_with('$') || lead.ends_with("${")
        };
        open.then_some(from)
    }

    fn candidates(&self, text: &str, from: usize, caret: usize, cx: &App) -> Vec<Offer> {
        let closed = text[caret..].starts_with('}');
        let brace = self.smart || text[..from].ends_with("${");
        let close = if brace && !closed { "}" } else { "" };
        let offer = |label: String, detail: String| Offer {
            insert: format!("{label}{close}").into(),
            detail: Some(detail.into()),
            kind: Some("symbol-variable".into()),
            ..Offer::new(label)
        };
        let from_task = t(cx, msg::SCRIPT_FROM_TASK_STATUS, &[]);
        let params = self
            .params
            .iter()
            .filter(|p| !p.name.is_empty() && !(self.smart && p.secret))
            .map(|p| {
                let label = if self.smart {
                    p.name.clone()
                } else {
                    param_env(&p.name)
                };
                let detail = if p.secret {
                    t(cx, common::SECRET_LABEL, &[])
                } else if p.default.is_empty() {
                    p.kind.clone()
                } else {
                    p.default.join(", ")
                };
                offer(label, detail)
            });
        let builtins = BUILTIN_VARS.iter().map(|b| {
            let label = if self.smart {
                (*b).to_owned()
            } else {
                builtin_env(b)
            };
            offer(label, from_task.clone())
        });
        params.chain(builtins).collect()
    }

    fn explain(&self, found: &Reference<'_>, cx: &App) -> Vec<String> {
        let Some(param) = found.param else {
            let words = if found.name.is_some() {
                msg::SCRIPT_ADE_SET_TOOLTIP
            } else {
                msg::SCRIPT_UNKNOWN_PARAM_TOOLTIP
            };
            return vec![t(cx, words, &[])];
        };
        let name = [("name", param.name.clone().into())];
        let mut lines = vec![t(cx, common::FIELD_PARAMETER_NAMED_LABEL, &name)];
        if param.secret {
            let words = if self.smart {
                msg::SCRIPT_SECRET_IN_PROMPT_ERROR
            } else {
                common::SECRET_LABEL
            };
            lines.push(t(cx, words, &[]));
        } else if !param.default.is_empty() {
            let value = [("value", param.default.join(", ").into())];
            lines.push(t(cx, msg::SCRIPT_DEFAULT_VALUE_LABEL, &value));
        }
        lines
    }

    /// Each variable `body` uses, in order of first use, with what a run gets for it.
    pub(crate) fn uses(&self, body: &str, cx: &App) -> Vec<(String, String)> {
        let mut names: Vec<String> = Vec::new();
        for name in self.refs(body).into_iter().filter_map(|r| r.name) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
            .into_iter()
            .map(|name| {
                let value = match self.param(&name) {
                    None => t(cx, msg::SCRIPT_FROM_TASK_STATUS, &[]),
                    Some(p) if p.secret && self.saved.contains(&name) => {
                        t(cx, msg::PARAMS_SECRET_VALUE_SAVED_STATUS, &[])
                    }
                    Some(p) if !p.secret && !p.default.is_empty() => p.default.join(", "),
                    Some(_) => t(cx, msg::SCRIPT_ASKED_AT_RUN_STATUS, &[]),
                };
                (name, value)
            })
            .collect()
    }
}

/// The script field's offers, tints and hover, over what the draft declares now.
pub(crate) struct ScriptSource(pub(crate) Rc<RefCell<ScriptVars>>);

impl SuggestSource for ScriptSource {
    fn offers(&self, text: &str, caret: usize, _all: bool, cx: &mut App) -> Option<Offers> {
        let vars = self.0.borrow();
        let from = vars.token(text, caret)?;
        let offers = vars.candidates(text, from, caret, cx);
        let word = &text[from..caret];
        let offers = if word.is_empty() {
            offers
        } else {
            rank(offers, word)
        };
        Some(Offers { from, offers })
    }

    fn tints(&self, text: &str, _: &App) -> Vec<Tint> {
        let vars = self.0.borrow();
        vars.refs(text)
            .into_iter()
            .map(|r| {
                if r.name.is_none() || (vars.smart && r.param.is_some_and(|p| p.secret)) {
                    Tint::unknown(r.range)
                } else {
                    Tint::variable(r.range, "editor-var")
                }
            })
            .collect()
    }

    fn hover(&self, text: &str, offset: usize, cx: &App) -> Option<Vec<SharedString>> {
        let vars = self.0.borrow();
        let refs = vars.refs(text);
        let found = refs.iter().find(|r| r.range.contains(&offset))?;
        Some(
            vars.explain(found, cx)
                .into_iter()
                .map(Into::into)
                .collect(),
        )
    }
}
