//! Agent settings and prompt texts as entries, and their merge base text.

use std::collections::{BTreeMap, BTreeSet};

use kira_agent_texts::{decode_overrides, encode_overrides};
use kira_base::json::go_text;
use kira_config::{RenderOptions, edit_yaml};
use kira_wire::configfs::Edit;
use serde_json::{Map, Value};

use crate::merge::{Verdict, decide, effective};
use crate::state::{indented, object, quoted};
use crate::value::{self, Ordered, Val, plain_dates};

pub(crate) const NOT_MAP: &str = "settings must be a mapping";
const BAD_PROMPTS: &str = "not a valid prompt overrides file";

/// A combined file split into entries: id to the compact text that is compared, and to the value
/// that is written.
#[derive(Clone, Debug, Default)]
pub struct EntrySet {
    pub canon: BTreeMap<String, String>,
    pub raw: BTreeMap<String, Value>,
    /// Environment names in file order (repos only).
    pub order: Vec<String>,
}

impl EntrySet {
    pub(crate) fn put(&mut self, id: String, value: &Val) -> Result<(), String> {
        self.canon.insert(id.clone(), value.canon()?);
        self.raw.insert(id, value.source());
        Ok(())
    }
}

/// The document as a mapping; `None` for a text that says nothing.
pub(crate) fn mapping(text: &[u8]) -> Result<Option<BTreeMap<String, Val>>, String> {
    if text.trim_ascii().is_empty() {
        return Ok(None);
    }
    match value::parse(text)? {
        None | Some(Val::Null) => Ok(None),
        Some(Val::Map(map)) => Ok(Some(map)),
        Some(_) => Err(NOT_MAP.to_owned()),
    }
}

/// Splits `settings.yaml`: env, MCP servers and hooks by name, permission lists by rule, other
/// top-level keys whole.
pub fn agent_settings_entries(text: &[u8]) -> Result<EntrySet, String> {
    let mut set = EntrySet::default();
    for (key, value) in mapping(text)?.unwrap_or_default() {
        match (key.as_str(), value.as_map()) {
            ("env" | "mcp_servers" | "hooks", Some(named)) => {
                for (name, value) in named {
                    set.put(format!("{key}/{name}"), value)?;
                }
            }
            ("permissions", Some(lists)) => {
                for (list, value) in lists {
                    let Val::Seq(items) = value else {
                        set.put(format!("permissions/{list}"), value)?;
                        continue;
                    };
                    for item in items {
                        set.put(format!("permissions/{list}/{}", item.sprint()), item)?;
                    }
                }
            }
            _ => set.put(key.clone(), &value)?,
        }
    }
    Ok(set)
}

/// Splits `llm-prompts.json` by prompt id; the value is the override text.
pub fn prompt_entries(text: &[u8]) -> Result<EntrySet, String> {
    let mut set = EntrySet::default();
    // The decoder's own message may quote a text.
    for (id, text) in decode_overrides(text).map_err(|_| BAD_PROMPTS.to_owned())? {
        set.put(id, &Val::Str(text))?;
    }
    Ok(set)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision<'a> {
    pub id: &'a str,
    pub verdict: Verdict,
    pub ours: Option<&'a str>,
    pub theirs: Option<&'a str>,
}

/// Every entry id with a verdict, sorted by id; a deactivated id is absent from `theirs` first.
pub fn plan_entries<'a>(
    ours: &'a BTreeMap<String, String>,
    base: &'a BTreeMap<String, String>,
    theirs: &'a BTreeMap<String, String>,
    deactivated: &BTreeSet<String>,
) -> Vec<Decision<'a>> {
    let ids: BTreeSet<&String> = [ours, base, theirs]
        .into_iter()
        .flat_map(BTreeMap::keys)
        .collect();
    let side = |map: &'a BTreeMap<String, String>, id: &str| map.get(id).map(String::as_str);
    ids.into_iter()
        .filter_map(|id| {
            let (mine, before) = (side(ours, id), side(base, id));
            let shared = effective(side(theirs, id), deactivated.contains(id));
            let verdict = decide(mine, before, shared);
            (verdict != Verdict::None).then_some(Decision {
                id,
                verdict,
                ours: mine,
                theirs: shared,
            })
        })
        .collect()
}

/// One permission list's local rules, in file order.
fn permission_items(ours: &[u8], list: &str) -> Vec<String> {
    let Ok(Some(top)) = mapping(ours) else {
        return Vec::new();
    };
    match top
        .get("permissions")
        .and_then(Val::as_map)
        .and_then(|lists| lists.get(list))
    {
        Some(Val::Seq(items)) => items.iter().map(Val::sprint).collect(),
        _ => Vec::new(),
    }
}

/// A settings document with no local file yet.
fn render_new(edits: &[Edit]) -> Result<Vec<u8>, String> {
    let mut root = Map::new();
    for edit in edits.iter().filter(|edit| !edit.unset) {
        let Some((last, parents)) = edit.path.split_last() else {
            continue;
        };
        let mut at = &mut root;
        for key in parents {
            let next = at
                .entry(key.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if !next.is_object() {
                *next = Value::Object(Map::new());
            }
            let Value::Object(map) = next else {
                return Err("configsync: a settings path crosses a value".to_owned());
            };
            at = map;
        }
        at.insert(last.clone(), edit.value.clone());
    }
    let root = Value::Object(root);
    let ordered = Ordered {
        value: &root,
        name_first: false,
    };
    kira_config::render(&ordered, &RenderOptions::default())
        .map(String::into_bytes)
        .map_err(|error| error.to_string())
}

pub(crate) fn utf8(text: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(text).map_err(|_| "yaml: invalid UTF-8".to_owned())
}

/// `settings.yaml` with the taken ids set to the shared value or removed; local comments and key
/// order outside the edited values stay.
pub fn apply_agent_entries(
    ours: &[u8],
    theirs: &EntrySet,
    take: &[String],
) -> Result<Vec<u8>, String> {
    let mut take: Vec<&String> = take.iter().collect();
    take.sort();
    let mut lists: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut edits = Vec::new();
    for id in take {
        let value = theirs.raw.get(id);
        if let Some((list, rule)) = id
            .strip_prefix("permissions/")
            .and_then(|rest| rest.split_once('/'))
        {
            let rules = lists
                .entry(list)
                .or_insert_with(|| permission_items(ours, list));
            if value.is_none() {
                rules.retain(|have| have != rule);
            } else if !rules.iter().any(|have| have == rule) {
                rules.push(rule.to_owned());
            }
            continue;
        }
        edits.push(Edit {
            path: id.splitn(2, '/').map(str::to_owned).collect(),
            value: value.cloned().unwrap_or(Value::Null),
            unset: value.is_none(),
        });
    }
    for list in ["allow", "deny"] {
        if let Some(rules) = lists.remove(list) {
            edits.push(Edit {
                path: vec!["permissions".to_owned(), list.to_owned()],
                unset: rules.is_empty(),
                value: rules.into_iter().map(Value::String).collect(),
            });
        }
    }
    let text = if ours.trim_ascii().is_empty() {
        render_new(&edits)?
    } else {
        edit_yaml(utf8(ours)?, &edits)
            .map_err(|error| error.to_string())?
            .into_bytes()
    };
    Ok(plain_dates(utf8(&text)?).into_bytes())
}

/// The overrides file with the taken ids set to the shared text or removed.
pub fn apply_prompt_entries(
    ours: &[u8],
    ours_set: &EntrySet,
    theirs: &EntrySet,
    take: &[String],
    now_ms: i64,
) -> Result<Vec<u8>, String> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut next: BTreeMap<String, String> = ours_set
        .raw
        .iter()
        .map(|(id, value)| (id.clone(), text(value)))
        .collect();
    for id in take {
        match theirs.raw.get(id) {
            Some(value) => next.insert(id.clone(), text(value)),
            None => next.remove(id),
        };
    }
    encode_overrides(ours, &next, now_ms)
}

/// A base file of entries: sorted by id, no end line.
pub fn encode_base(canon: &BTreeMap<String, String>) -> Result<String, String> {
    let fields: Vec<(&str, String)> = canon
        .iter()
        .map(|(id, text)| (id.as_str(), quoted(text)))
        .collect();
    indented(&object(&fields))
}

pub fn decode_base(data: &[u8]) -> Result<BTreeMap<String, String>, String> {
    if data.is_empty() {
        return Ok(BTreeMap::new());
    }
    serde_json::from_slice::<Option<BTreeMap<String, String>>>(data)
        .map(Option::unwrap_or_default)
        .map_err(|_| "configsync: unreadable base".to_owned())
}

/// The compact form of a value a test or a caller holds.
pub fn canon_of(value: &Value) -> String {
    go_text(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_entry_decides_alone() {
        let map = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let ours = map(&[
            ("env/A", r#""1""#),
            ("mcp_servers/x", r#"{"url":"u"}"#),
            ("mcp_servers/mine", r#"{"url":"m"}"#),
        ]);
        let base = map(&[("env/A", r#""1""#), ("mcp_servers/x", r#"{"url":"u"}"#)]);
        let theirs = map(&[
            ("env/A", r#""2""#),
            ("mcp_servers/x", r#"{"url":"u"}"#),
            ("mcp_servers/y", r#"{"url":"y"}"#),
            ("hooks/h", r#"{"event":"turn_end"}"#),
        ]);
        let off = BTreeSet::from(["hooks/h".to_owned()]);
        let got = plan_entries(&ours, &base, &theirs, &off);
        let ids: Vec<_> = got.iter().map(|d| d.id).collect();
        assert_eq!(ids, ["env/A", "mcp_servers/y"]);
        assert!(got.iter().all(|d| d.verdict == Verdict::Take));
    }
}
