//! The permission rules of a run. OpenCode evaluates patterns in order and the last match wins,
//! so rules are a list, never a map, on the way in and out.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap as _, Serializer};

use crate::error::{AgentError, ErrorKind};
use crate::headless::HeadlessSpec;
use crate::opencode::facts::{BUILTIN_IDS, builtin_tool};

/// One permission key's rules: pattern and action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RuleSet(Vec<(String, String)>);

/// Rules by permission key.
pub(super) type Rules = BTreeMap<String, RuleSet>;

const ANY: &str = "*";

impl RuleSet {
    pub(super) fn all(action: &str) -> Self {
        Self(vec![(ANY.to_owned(), action.to_owned())])
    }

    /// Appends the rule; an earlier one of the same pattern leaves.
    pub(super) fn add(&mut self, pattern: &str, action: &str) {
        self.0.retain(|(known, _)| known != pattern);
        self.0.push((pattern.to_owned(), action.to_owned()));
    }

    fn has_star(&self) -> bool {
        self.0.iter().any(|(pattern, _)| pattern == ANY)
    }

    fn has_action(&self, action: &str) -> bool {
        self.0.iter().any(|(_, known)| known == action)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(pattern, action)| (pattern.as_str(), action.as_str()))
    }

    /// Adds Kira's rules to these, the user's: allows after `*`, the rest last. Answers the
    /// allows a user deny already covers, which are dropped.
    pub(super) fn merge_under_user(&mut self, add: Self) -> Vec<String> {
        let (mut allows, mut others, mut shadowed) = (Vec::new(), Vec::new(), Vec::new());
        for rule in add.0 {
            if rule.1 != "allow" {
                others.push(rule);
            } else if self
                .iter()
                .any(|(pattern, action)| action == "deny" && deny_covers(pattern, &rule.0))
            {
                shadowed.push(rule.0);
            } else {
                allows.push(rule);
            }
        }
        for (allowed, _) in &allows {
            self.0.retain(|(pattern, _)| pattern != allowed);
        }
        let at = self.0.iter().position(|(pattern, _)| pattern == ANY);
        let at = at.map_or(0, |at| at + 1);
        self.0.splice(at..at, allows);
        for (pattern, action) in &others {
            self.add(pattern, action);
        }
        shadowed
    }

    /// `first`'s rules before these, but for the patterns these have.
    pub(super) fn under(self, first: Self) -> Self {
        let mut rules: Vec<_> = first
            .0
            .into_iter()
            .filter(|(pattern, _)| !self.0.iter().any(|(mine, _)| mine == pattern))
            .collect();
        rules.extend(self.0);
        Self(rules)
    }
}

/// Whether a deny on `deny` matches all that `allow` matches. `*` never shadows: Kira's allows
/// sit after it.
fn deny_covers(deny: &str, allow: &str) -> bool {
    deny == allow
        || (deny != ANY
            && deny
                .strip_suffix('*')
                .is_some_and(|prefix| allow.starts_with(prefix)))
}

impl Serialize for RuleSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let [(pattern, action)] = self.0.as_slice()
            && pattern == ANY
        {
            return serializer.serialize_str(action);
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (pattern, action) in &self.0 {
            map.serialize_entry(pattern, action)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for RuleSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;

        impl<'de> Visitor<'de> for Read {
            type Value = RuleSet;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a permission rule as a string or an object")
            }

            fn visit_str<E>(self, action: &str) -> Result<RuleSet, E> {
                Ok(RuleSet::all(action))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RuleSet, A::Error> {
                let mut rules = Vec::new();
                while let Some(rule) = map.next_entry::<String, String>()? {
                    rules.push(rule);
                }
                Ok(RuleSet(rules))
            }
        }

        deserializer.deserialize_any(Read)
    }
}

/// Every rule of `src` appended to its key of `dst`.
pub(super) fn merge_rules(dst: &mut Rules, src: Rules) {
    for (key, rules) in src {
        let into = dst.entry(key).or_default();
        for (pattern, action) in rules.0 {
            into.add(&pattern, &action);
        }
    }
}

fn unsupported(entry: &str) -> AgentError {
    AgentError::new(
        ErrorKind::Unsupported,
        format!("OpenCode can't run with the tool entry {entry}."),
    )
}

/// An MCP tool's permission key (unverified); a server's wildcard is `<server>_*`.
fn mcp_key(server: &str, tool: &str) -> String {
    if tool.is_empty() {
        format!("{server}_*")
    } else {
        format!("{server}_{tool}")
    }
}

/// The key of one Kira (Claude vocabulary) tool name or MCP tool name.
fn tool_key(name: &str) -> Option<String> {
    if let Some(id) = builtin_tool(name) {
        return Some(id.to_owned());
    }
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__").unwrap_or((rest, ""));
    (!server.is_empty()).then(|| mcp_key(server, tool))
}

/// Claude's `prefix:*` is the glob `prefix*`.
fn bash_pattern(argument: &str) -> String {
    match argument.strip_suffix(":*") {
        Some(prefix) => format!("{prefix}*"),
        None => argument.to_owned(),
    }
}

/// Claude's `//abs/**` is an absolute glob; one leading slash is relative to the project root.
fn edit_pattern(argument: &str) -> &str {
    if argument.starts_with("//") {
        &argument[1..]
    } else {
        argument.strip_prefix('/').unwrap_or(argument)
    }
}

pub(super) fn translate_rules(entries: &[String], action: &str) -> Result<Rules, AgentError> {
    let mut out = Rules::new();
    for entry in entries {
        let Some((name, rest)) = entry.split_once('(') else {
            let key = tool_key(entry).ok_or_else(|| unsupported(entry))?;
            out.entry(key).or_default().add(ANY, action);
            continue;
        };
        let argument = rest
            .strip_suffix(')')
            .filter(|argument| !argument.is_empty())
            .ok_or_else(|| unsupported(entry))?;
        let (key, pattern) = match name {
            "Bash" => ("bash", bash_pattern(argument)),
            // The edit permission covers write and patch too.
            "Edit" | "Write" => ("edit", edit_pattern(argument).to_owned()),
            _ => return Err(unsupported(entry)),
        };
        out.entry(key.to_owned()).or_default().add(&pattern, action);
    }
    Ok(out)
}

/// The run's own tool rules; a deny wins over an allow of the same pattern.
fn base_rules(spec: &HeadlessSpec) -> Result<Rules, AgentError> {
    let mut allow = translate_rules(&spec.allowed_tools, "allow")?;
    merge_rules(&mut allow, translate_rules(&spec.disallowed_tools, "deny")?);
    Ok(allow)
}

/// Turns off every built-in outside `spec.tools`; `None` leaves all on.
fn disabled_builtins(spec: &HeadlessSpec) -> Result<BTreeMap<String, bool>, AgentError> {
    let Some(tools) = &spec.tools else {
        return Ok(BTreeMap::new());
    };
    let mut keep = Vec::new();
    for tool in tools {
        keep.push(tool_key(tool).ok_or_else(|| unsupported(tool))?);
    }
    Ok(BUILTIN_IDS
        .iter()
        .filter(|id| !keep.iter().any(|kept| kept == *id))
        .map(|id| ((*id).to_owned(), false))
        .collect())
}

/// Denies every built-in that `rules` and `off` leave unset, and closes pattern-only allow lists:
/// such a list leaves every other command at the default, which allows.
fn isolate(rules: &mut Rules, off: &BTreeMap<String, bool>) {
    for id in BUILTIN_IDS {
        if !off.contains_key(id) {
            rules
                .entry(id.to_owned())
                .or_insert_with(|| RuleSet::all("deny"));
        }
    }
    for set in rules.values_mut() {
        if !set.has_star() && set.has_action("allow") {
            set.0.insert(0, (ANY.to_owned(), "deny".to_owned()));
        }
    }
}

/// The `permission` and `tools` keys of a run. Nothing may prompt: nobody is there to answer.
pub(super) fn run_permissions(
    spec: &HeadlessSpec,
) -> Result<(Rules, BTreeMap<String, bool>), AgentError> {
    let mut rules = base_rules(spec)?;
    let off = disabled_builtins(spec)?;
    if spec.isolated {
        isolate(&mut rules, &off);
    }
    rules.insert("doom_loop".to_owned(), RuleSet::all("deny"));
    let mut dirs = RuleSet::all("deny");
    for dir in &spec.add_dirs {
        let dir = dir.to_string_lossy();
        dirs.add(&format!("{}/**", dir.trim_end_matches('/')), "allow");
    }
    rules.insert("external_directory".to_owned(), dirs);
    Ok((rules, off))
}
