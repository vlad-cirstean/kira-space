//! The list `steps.set` takes. Validation is shape only; Kira never refuses a transition.

use serde_json::{Map, Value};

use crate::space::StepEntry;

const MAX_ENTRIES: usize = 50;
const MAX_SUBSTEPS: usize = 20;
pub(crate) const MAX_NAME_CHARS: usize = 80;
const MAX_GOAL_CHARS: usize = 500;
pub(crate) const MAX_REASON_CHARS: usize = 1000;

const FIELDS: [&str; 6] = ["name", "goal", "onFail", "state", "reason", "steps"];
const STATES: [&str; 4] = ["pending", "partial", "done", "skipped"];

/// The refusal of a text over `max` characters, naming the limit, the length and the text.
pub(crate) fn too_long(field: &str, value: &str, max: usize) -> Result<(), String> {
    let count = value.chars().count();
    if count > max {
        return Err(format!(
            "{field} is {count} characters, at most {max}: {value:?}"
        ));
    }
    Ok(())
}

/// The keys of `map` that `known` does not name, sorted.
pub(crate) fn stray_keys(map: &Map<String, Value>, known: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut stray: Vec<&str> = map
        .keys()
        .map(String::as_str)
        .filter(|key| !known(key))
        .collect();
    stray.sort_unstable();
    stray
}

/// Decodes and checks the list at `path`. At depth 0 an entry may carry substeps; a substep list
/// has one level only.
pub(crate) fn entries(raw: &Value, depth: usize, path: &str) -> Result<Vec<StepEntry>, String> {
    let list = raw.as_array().map_or(&[][..], Vec::as_slice);
    let limit = if depth == 0 {
        MAX_ENTRIES
    } else {
        MAX_SUBSTEPS
    };
    if list.len() > limit {
        return Err(format!("{path} has at most {limit} entries."));
    }
    let mut out: Vec<StepEntry> = Vec::with_capacity(list.len());
    let empty = Map::new();
    for (index, value) in list.iter().enumerate() {
        let object = value.as_object().unwrap_or(&empty);
        let at = format!("{path}[{index}]");
        let stray = stray_keys(object, |key| FIELDS.contains(&key));
        if !stray.is_empty() {
            return Err(format!(
                "{at} has no field {}; use {}.",
                stray.join(", "),
                FIELDS.join(", ")
            ));
        }
        let mut entry = read(object, &at)?;
        check(&entry, &out, &at, path)?;
        if let Some(sub) = object.get("steps") {
            if depth > 0 {
                return Err(format!("{at}.steps: substeps have one level only."));
            }
            entry.steps = Some(entries(sub, depth + 1, &format!("{at}.steps"))?);
        }
        out.push(entry);
    }
    Ok(out)
}

fn read(object: &Map<String, Value>, at: &str) -> Result<StepEntry, String> {
    let text = |key: &str| match object.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.trim().to_owned()),
        Some(_) => Err(format!("{at}.{key} must be a string.")),
    };
    Ok(StepEntry {
        name: text("name")?,
        goal: text("goal")?,
        on_fail: text("onFail")?,
        state: text("state")?,
        reason: text("reason")?,
        steps: None,
    })
}

fn check(entry: &StepEntry, seen: &[StepEntry], at: &str, path: &str) -> Result<(), String> {
    let name = entry.name.chars().count();
    if name == 0 || name > MAX_NAME_CHARS {
        return Err(format!("{at}.name needs 1 to {MAX_NAME_CHARS} characters."));
    }
    if seen.iter().any(|other| other.name == entry.name) {
        return Err(format!("name {:?} is used twice in {path}.", entry.name));
    }
    if entry.on_fail.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "{at}.onFail has at most {MAX_NAME_CHARS} characters."
        ));
    }
    too_long(&format!("{at}.goal"), &entry.goal, MAX_GOAL_CHARS)?;
    too_long(&format!("{at}.reason"), &entry.reason, MAX_REASON_CHARS)?;
    if !entry.state.is_empty() && !STATES.contains(&entry.state.as_str()) {
        return Err(format!("{at}.state is one of {}.", STATES.join(", ")));
    }
    Ok(())
}
