//! Every value the Go flow tests store under `apps/kira-space/tests/contract` decodes strictly
//! into a wire type and encodes back to itself. The key names the type: a row of
//! `contract-types.json` for the file and key, or the key alone, else the key's prefix.
//!
//! The same holds for `testdata/recorded`, which must have a value of every method, event, host
//! call and stream message in each direction that carries data.

mod registry;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

const CONTRACTS: &str = "../../../kira-space/tests/contract";
const TABLE: &str = "../../../kira-space/cmd/genwire/testdata/contract-types.json";
const RECORDED: &str = "testdata/recorded";
const RECORD: &str =
    "KIRA_WIRE_RECORD=write go test -tags server ./apps/kira-space/cmd/wirerecord -run TestRecord";

type Decoder = fn(&Value) -> Result<Value, String>;

fn rt<T: DeserializeOwned + Serialize>(value: &Value) -> Result<Value, String> {
    let typed: T = kira_wire::decode(value.clone()).map_err(|error| error.to_string())?;
    serde_json::to_value(typed).map_err(|error| error.to_string())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Table {
    max_none: usize,
    /// A bare key row skips that key in every contract file, so the rows alone bound nothing.
    max_none_values: usize,
    keys: BTreeMap<String, Entry>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Row {
    Type(String),
    /// Fields present must exist in the type; the contract leaves the others out.
    Partial(String),
    None(String),
}

#[derive(serde::Deserialize)]
struct Entry {
    #[serde(flatten)]
    row: Row,
    /// Where a partial row's missing fields come from: a recorded name and the path below its
    /// value. The key's own method or channel by default.
    from: Option<String>,
}

/// `repo.open` is `GitService.RepoOpen`.
fn git_method(request: &str) -> String {
    let mut name = String::from("GitService.");
    for segment in request.split('.') {
        let mut chars = segment.chars();
        name.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        name.push_str(chars.as_str());
    }
    name
}

fn method(name: &str) -> Option<(Decoder, Decoder)> {
    registry::METHODS
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|&(_, args, result)| (args, result))
}

fn by_prefix(key: &str) -> Option<Decoder> {
    let name = key.split_once('#').map_or(key, |(name, _)| name);
    if key.starts_with("error:") {
        return Some(rt::<String>);
    }
    if let Some(args) = name.strip_prefix("args:") {
        let found = match args.strip_prefix("git:") {
            Some(request) => method(&git_method(request)),
            None => method(args),
        };
        return found.map(|(args, _)| args);
    }
    // The mobile server pushes the same payloads over server-sent events.
    if let Some(channel) = name
        .strip_prefix("event:")
        .or_else(|| name.strip_prefix("sse:"))
    {
        return registry::CHANNELS
            .iter()
            .find(|(n, _)| *n == channel)
            .map(|&(_, d)| d);
    }
    match name.strip_prefix("git:") {
        Some(request) => method(&git_method(request)),
        None => method(name),
    }
    .map(|(_, result)| result)
}

fn named(expr: &str) -> Option<Decoder> {
    registry::TYPES
        .iter()
        .find(|(n, _)| *n == expr)
        .map(|&(_, d)| d)
}

fn is_zero(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(is_zero),
    }
}

/// The path of the first difference. A missing field equals the zero value, `null` an empty list
/// or map. A partial row ignores the fields the stored value leaves out.
fn difference(want: &Value, got: &Value, partial: bool) -> Option<String> {
    let differs = || Some(format!(": stored {want}, encoded {got}"));
    match (want, got) {
        (Value::Object(want), Value::Object(got)) => {
            let keys: BTreeSet<&String> = if partial {
                want.keys().collect()
            } else {
                want.keys().chain(got.keys()).collect()
            };
            keys.into_iter().find_map(|key| {
                let inner = match (want.get(key), got.get(key)) {
                    (Some(want), Some(got)) => difference(want, got, partial),
                    (Some(one), None) | (None, Some(one)) => {
                        (!is_zero(one)).then(|| String::from(": only on one side"))
                    }
                    (None, None) => None,
                };
                inner.map(|rest| format!(".{key}{rest}"))
            })
        }
        (Value::Array(want), Value::Array(got)) if want.len() == got.len() => {
            want.iter().zip(got).enumerate().find_map(|(i, (w, g))| {
                difference(w, g, partial).map(|rest| format!("[{i}]{rest}"))
            })
        }
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => None,
        (Value::Null, Value::Array(a)) | (Value::Array(a), Value::Null) if a.is_empty() => None,
        (Value::Null, Value::Object(o)) | (Value::Object(o), Value::Null) if o.is_empty() => None,
        _ if want == got => None,
        _ => differs(),
    }
}

/// Zero values a hand-kept type writes and Go omits: message and path.
const OMITTED_BY_GO: [(&str, &str); 2] = [
    ("GitService.OpRun", "[0].params.op.force"),
    ("graphplane.inFrame", ".n"),
];

/// The paths of the keys `got` has and `want` leaves out, zero values included.
fn unrecorded(want: &Value, got: &Value, path: &str, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Object(want), Value::Object(got)) => {
            for (key, got) in got {
                let path = format!("{path}.{key}");
                match want.get(key) {
                    Some(want) => unrecorded(want, got, &path, out),
                    None => out.push(path),
                }
            }
        }
        (Value::Array(want), Value::Array(got)) => {
            for (i, (want, got)) in want.iter().zip(got).enumerate() {
                unrecorded(want, got, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// The recorded name a contract key's value comes from.
fn source(key: &str) -> String {
    let name = key.split_once('#').map_or(key, |(name, _)| name);
    if let Some(channel) = name
        .strip_prefix("event:")
        .or_else(|| name.strip_prefix("sse:"))
    {
        return channel.to_owned();
    }
    match name.strip_prefix("git:") {
        Some(request) => git_method(request),
        None => name.to_owned(),
    }
}

/// The value Go sent at `from`: a method's result, a channel's payload or a stream message.
/// A last segment `[]` wraps the value in a list, to complete every list of a map.
fn template(files: &BTreeMap<String, Recorded>, from: &str) -> Option<Value> {
    let (from, wrap) = match from.strip_suffix("/[]") {
        Some(from) => (from, true),
        None => (from, false),
    };
    let mut path = from.split('/');
    let name = path.next()?;
    let directions = files.values().find_map(|recorded| recorded.get(name))?;
    let mut value = ["result", "payload", "toUi"]
        .iter()
        .find_map(|direction| directions.get(*direction))?;
    for segment in path {
        value = match value {
            // `0` is a list's first element; any other segment is read from that element.
            Value::Array(items) if segment == "0" => items.first()?,
            Value::Array(items) => items.first()?.get(segment)?,
            _ => value.get(segment)?,
        };
    }
    Some(if wrap {
        Value::Array(vec![value.clone()])
    } else {
        value.clone()
    })
}

/// Adds to `value` every field `full` has and it leaves out.
fn complete(value: &mut Value, full: &Value) {
    match (value, full) {
        (Value::Object(value), Value::Object(full)) => {
            for (key, full) in full {
                match value.get_mut(key) {
                    Some(value) => complete(value, full),
                    None => {
                        value.insert(key.clone(), full.clone());
                    }
                }
            }
        }
        (Value::Array(values), Value::Array(full)) => {
            if let Some(first) = full.first() {
                values.iter_mut().for_each(|value| complete(value, first));
            }
        }
        (Value::Array(values), full) => values.iter_mut().for_each(|value| complete(value, full)),
        // A map of lists, completed from one list.
        (Value::Object(entries), full @ Value::Array(_)) => {
            entries.values_mut().for_each(|value| complete(value, full));
        }
        _ => {}
    }
}

/// A missing or unreadable fixture fails the test with its path.
fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    serde_json::from_str(&read(path)?).map_err(|error| format!("{}: {error}", path.display()))
}

fn listed(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    std::fs::read_dir(dir)
        .and_then(|entries| entries.map(|entry| entry.map(|e| e.path())).collect())
        .map_err(|error| format!("{}: {error}", dir.display()))
}

fn recorded() -> Result<BTreeMap<String, Recorded>, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(RECORDED);
    let mut files = BTreeMap::new();
    for path in listed(&root)? {
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        files.insert(file.into_owned(), json(&path)?);
    }
    Ok(files)
}

#[test]
fn contracts_round_trip() -> Result<(), String> {
    let strict = cfg!(feature = "strict");
    assert!(strict, "run with `--features kira-wire/strict`");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let table: Table = json(&root.join(TABLE))?;

    let mut files: Vec<_> = listed(&root.join(CONTRACTS))?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();

    let samples = recorded()?;
    let mut failures = Vec::new();
    let mut used = BTreeSet::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut untyped = BTreeMap::<&str, usize>::new();
    for path in &files {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let entries: BTreeMap<String, Value> = json(path)?;
        for (key, want) in &entries {
            // A row for one file reads "<file> <key>": scenarios reuse short keys for unlike
            // values.
            let row = table
                .keys
                .get_key_value(&format!("{file} {key}"))
                .or_else(|| table.keys.get_key_value(key));
            let from = row
                .and_then(|(_, entry)| entry.from.clone())
                .unwrap_or_else(|| source(key));
            let (kind, decoder, partial) = match row {
                Some((row_key, entry)) => {
                    used.insert(row_key.as_str());
                    match &entry.row {
                        Row::Type(expr) => ("type", named(expr), false),
                        Row::Partial(expr) => ("partial", named(expr), true),
                        Row::None(reason) => {
                            *untyped.entry(reason.as_str()).or_default() += 1;
                            continue;
                        }
                    }
                }
                None => ("prefix", by_prefix(key), false),
            };
            let Some(decoder) = decoder else {
                failures.push(format!("{file} {key}: unclassified"));
                continue;
            };
            *counts.entry(kind).or_default() += 1;
            let mut input = want.clone();
            if partial && let Some(full) = template(&samples, &from) {
                complete(&mut input, &full);
            }
            match decoder(&input) {
                Err(error) => failures.push(format!("{file} {key}: {error}")),
                Ok(got) => {
                    if let Some(at) = difference(want, &got, partial) {
                        failures.push(format!("{file} {key}: {at}"));
                    }
                }
            }
        }
    }
    for key in table.keys.keys().filter(|key| !used.contains(key.as_str())) {
        failures.push(format!("stale row {key}"));
    }
    let none = table
        .keys
        .values()
        .filter(|entry| matches!(entry.row, Row::None(_)))
        .count();
    if none > table.max_none {
        failures.push(format!(
            "{none} rows with no type, at most {}",
            table.max_none
        ));
    }
    let skipped: usize = untyped.values().sum();
    if skipped > table.max_none_values {
        failures.push(format!(
            "{skipped} values with no type, at most {}",
            table.max_none_values
        ));
    }

    println!("{} files, typed values: {counts:?}", files.len());
    println!("{none} rows, {skipped} values with no type: {untyped:?}");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}

/// Name to direction to value, as one recorded file holds them.
type Recorded = BTreeMap<String, BTreeMap<String, Value>>;

#[test]
fn every_message_has_a_recorded_value_that_round_trips() -> Result<(), String> {
    let strict = cfg!(feature = "strict");
    assert!(strict, "run with `--features kira-wire/strict`");
    let mut files = recorded()?;
    let mut failures = Vec::new();
    for &(file, name, direction, decoder) in registry::RECORDED {
        let value = files
            .get_mut(file)
            .and_then(|recorded| recorded.get_mut(name))
            .and_then(|directions| directions.remove(direction));
        let Some(want) = value else {
            failures.push(format!("{name} {direction}: no recorded value in {file}"));
            continue;
        };
        let plain = registry::PLAIN_RECORDED
            .iter()
            .any(|row| row.1 == name && row.2 == direction);
        match decoder(&want) {
            Err(error) => failures.push(format!("{name} {direction}: {error}")),
            Ok(got) => {
                let mut added = Vec::new();
                if plain {
                    unrecorded(&want, &got, "", &mut added);
                }
                for at in added {
                    if !OMITTED_BY_GO.contains(&(name, at.as_str())) {
                        failures.push(format!(
                            "{name} {direction}: {at}: not in the recorded value"
                        ));
                    }
                }
                if let Some(at) = difference(&want, &got, false) {
                    failures.push(format!("{name} {direction}: {at}"));
                }
            }
        }
    }
    for (file, recorded) in &files {
        for (name, directions) in recorded {
            for direction in directions.keys() {
                failures.push(format!(
                    "{name} {direction}: recorded in {file}, but no such message"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, re-record with `{RECORD}`:\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}
