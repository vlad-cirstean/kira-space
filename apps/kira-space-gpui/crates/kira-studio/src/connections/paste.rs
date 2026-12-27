//! Reads labelled credentials, `.env` blocks, DSNs and client command lines out of pasted text.
//! A port of the web parser. Passwords are held as [`Secret`]; nothing here logs, and a note or a
//! label never carries a pasted value.

use crate::sql::is_space;
use std::fmt;
use std::sync::LazyLock;

use kira_core::work::git_credential::Secret;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;
use regex::Regex;

use super::{is_aws_kind, is_file_kind};

mod cli;

use cli::{client_of, scan_cli};

pub const MAX_PASTE_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Host,
    Port,
    Database,
    Username,
    Password,
    Region,
    Profile,
    AuthSource,
}

/// The key as written (`PGPASSWORD`, `-u`), so the user sees why a value matched, or what stands in
/// for one.
#[derive(Clone, Copy, Debug)]
pub enum Label<'a> {
    Written(&'a str),
    Named(Message),
}

pub enum Value {
    Plain(String),
    Hidden(Secret),
}

/// Hides both variants: a plain value can be a mistyped password.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Plain(_) => "Plain(..)",
            Self::Hidden(_) => "Hidden(..)",
        })
    }
}

#[derive(Debug)]
pub struct Candidate {
    pub value: Value,
    pub guessed: bool,
    label: Result<String, Message>,
}

impl Candidate {
    pub fn label(&self) -> Label<'_> {
        label_ref(&self.label)
    }
}

/// A recognised label whose value cannot be used.
#[derive(Debug)]
pub struct Note {
    label: Result<String, Message>,
    pub reason: Message,
}

impl Note {
    pub fn label(&self) -> Label<'_> {
        label_ref(&self.label)
    }
}

fn label_ref(label: &Result<String, Message>) -> Label<'_> {
    match label {
        Ok(written) => Label::Written(written),
        Err(named) => Label::Named(*named),
    }
}

#[derive(Debug, Default)]
pub struct Paste {
    /// In the order the text first named them.
    pub fields: Vec<(Field, Vec<Candidate>)>,
    pub notes: Vec<Note>,
    /// Lines with no recognised label: counted, never echoed, since they may hold secrets.
    pub unrecognised: usize,
    pub too_long: bool,
}

impl Paste {
    pub fn candidates(&self, field: Field) -> &[Candidate] {
        self.fields
            .iter()
            .find(|(held, _)| *held == field)
            .map_or(&[], |(_, list)| list)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Field(Field),
    AwsSecret,
    Schema,
}

const PREFIX: &str = r"(?:pg|(?:postgres|postgresql|mysql|mariadb|mongo|mongodb|redis|kafka|clickhouse|db|database|spring[_.]datasource|sasl|aws)[_.\- ]?)";

const WORDS: &[(Slot, &[&str])] = &[
    (
        Slot::AwsSecret,
        &[
            "access key id",
            "access key",
            "secret access key",
            "session token",
        ],
    ),
    (
        Slot::Field(Field::Username),
        &[
            "username",
            "user name",
            "user id",
            "userid",
            "user",
            "uid",
            "login",
            "role",
            "account",
            "principal",
        ],
    ),
    (
        Slot::Field(Field::Password),
        &[
            "password",
            "passwd",
            "pass phrase",
            "passphrase",
            "pass",
            "pwd",
            "secret",
            "token",
            r"root[_.\- ]?password",
            r"rediscli[_.\- ]?auth",
        ],
    ),
    (
        Slot::Field(Field::Host),
        &[
            "hostname",
            "host name",
            "host",
            "server",
            "address",
            "addr",
            "endpoint",
            "data source",
            "datasource",
            "bootstrap servers",
            "brokers",
            "broker",
        ],
    ),
    (Slot::Field(Field::Port), &["port"]),
    (Slot::Schema, &["schema"]),
    (
        Slot::Field(Field::Database),
        &[
            "database",
            "dbname",
            "db name",
            "db",
            "initial catalog",
            "catalog",
            "service name",
            "service",
            "sid",
        ],
    ),
    (Slot::Field(Field::Region), &["default region", "region"]),
    (Slot::Field(Field::Profile), &["profile"]),
    (
        Slot::Field(Field::AuthSource),
        &[
            "authsource",
            "auth source",
            "authenticationdatabase",
            "auth db",
        ],
    ),
];

fn word_source(word: &str) -> String {
    if word.contains('[') {
        word.to_owned()
    } else {
        word.replace(' ', r"[ _.\-]?")
    }
}

fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

/// Each slot with the whole-key pattern of its words.
static SLOTS: LazyLock<Vec<(Slot, Option<Regex>)>> = LazyLock::new(|| {
    WORDS
        .iter()
        .map(|(slot, words)| {
            let words: Vec<String> = words.iter().map(|w| word_source(w)).collect();
            let source = format!("(?i-u)^(?:{PREFIX})?(?:{})$", words.join("|"));
            (*slot, pattern(&source))
        })
        .collect()
});

/// MongoDB's docker image names: `MONGO_INITDB_ROOT_USERNAME` and `_PASSWORD`.
static INITDB: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern("(?i-u)^mongo_initdb_root_(username|password)$"));

/// Group 1 the key, group 2 an explicit separator, group 3 a whitespace-only one.
static HIT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let mut keys = vec!["mongo[_.]initdb[_.]root[_.](?:username|password)".to_owned()];
    keys.extend(
        WORDS
            .iter()
            .flat_map(|(_, words)| words.iter().map(|w| word_source(w))),
    );
    // Longest first; the required separator forces backtracking to the right alias anyway.
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    pattern(&format!(
        r"(?i-u)((?:{PREFIX})?(?:{}))(?:[ \t]*(=>|->|:=|:|=)[ \t]*|([ \t]+))",
        keys.join("|")
    ))
});

fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

fn classify(key: &str) -> Option<Slot> {
    if let Some(found) = INITDB.as_ref().and_then(|p| p.captures(key)) {
        return Some(Slot::Field(if found[1].eq_ignore_ascii_case("username") {
            Field::Username
        } else {
            Field::Password
        }));
    }
    SLOTS
        .iter()
        .find(|(_, p)| p.as_ref().is_some_and(|p| p.is_match(key)))
        .map(|(slot, _)| *slot)
}

struct Raw {
    slot: Slot,
    value: String,
    guessed: bool,
    label: Result<String, Message>,
}

struct Hit {
    index: usize,
    key_end: usize,
    slot: Slot,
    explicit: bool,
    value_start: usize,
}

/// Whether the text before a key delimits a pair; a single space does only before an explicit
/// separator.
fn valid_hit(line: &str, hit: &Hit) -> bool {
    let before = &line[..hit.index];
    if before.trim_matches(is_space).is_empty() {
        return true;
    }
    if before.trim_end_matches([' ', '\t']).ends_with([';', ','])
        || before.ends_with('\t')
        || before.ends_with("  ")
    {
        return true;
    }
    before.ends_with(' ') && hit.explicit
}

/// The first key at or after `from` that starts a pair.
fn next_hit(line: &str, mut from: usize) -> Option<Hit> {
    let re = HIT.as_ref()?;
    while from <= line.len() {
        let found = re.captures_at(line, from)?;
        let (whole, key) = (found.get(0)?, found.get(1)?);
        let glued = line[..whole.start()]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        if glued {
            // Every key starts with an ASCII letter.
            from = whole.start() + 1;
            continue;
        }
        if let Some(slot) = classify(key.as_str()) {
            let hit = Hit {
                index: whole.start(),
                key_end: key.end(),
                slot,
                explicit: found.get(2).is_some(),
                value_start: whole.end(),
            };
            if valid_hit(line, &hit) {
                return Some(hit);
            }
        }
        // Resume right after the key so a label inside this separator span is still seen.
        from = key.end();
    }
    None
}

/// The text of a quoted value, where it ends and whether its quote closed.
fn read_quoted(line: &str, start: usize, quote: char) -> (String, usize, bool) {
    let mut out = String::new();
    let mut chars = line[start + 1..].char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let escaped = (quote == '"' && c == '\\')
            .then(|| chars.next_if(|(_, next)| matches!(next, '"' | '\\')))
            .flatten();
        if let Some((_, next)) = escaped {
            out.push(next);
        } else if c == quote {
            return (out, start + 1 + at + 1, true);
        } else {
            out.push(c);
        }
    }
    (out, line.len(), false)
}

fn scan_line(line: &str, out: &mut Vec<Raw>) {
    let mut at = 0;
    while let Some(hit) = next_hit(line, at) {
        let first = line[hit.value_start..].chars().next();
        let (value, guessed) = if let Some(quote @ ('"' | '\'' | '`')) = first {
            let (value, end, terminated) = read_quoted(line, hit.value_start, quote);
            at = end;
            (value, !terminated)
        } else {
            let end = next_hit(line, hit.value_start).map_or(line.len(), |next| next.index);
            let value = line
                .get(hit.value_start..end)
                .unwrap_or_default()
                .trim_matches(is_space);
            let value = value
                .strip_suffix([';', ','])
                .unwrap_or(value)
                .trim_matches(is_space);
            at = end.max(hit.value_start);
            (value.to_owned(), false)
        };
        if !value.is_empty() {
            out.push(Raw {
                slot: hit.slot,
                value,
                guessed,
                label: Ok(line[hit.index..hit.key_end].to_owned()),
            });
        }
        // A zero-width advance would loop.
        if at <= hit.index {
            at = hit.key_end;
        }
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

static SET_PREFIX: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i-u)^(?:export|set)[ \t]+"));
static URI_LIKE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i-u)^[a-z][a-z0-9+.-]*://"));
static BRACKETED_HOST: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^\[([^\]]+)\](?::([0-9]+))?$"));
static HOST_PORT: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^([^:\s]+):([0-9]+)$"));

fn normalise(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n").replace(
        |c| {
            matches!(
                c,
                '\u{a0}' | '\u{1680}' | '\u{2000}'
                    ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
            )
        },
        " ",
    );
    text.split('\n')
        .map(|part| part.trim_matches(is_space))
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//"))
        .map(|l| {
            let end = SET_PREFIX
                .as_ref()
                .and_then(|p| p.find(l))
                .map_or(0, |found| found.end());
            l[end..].to_owned()
        })
        .collect()
}

/// A candidate still in plain text, so that equal values can collapse.
struct Found {
    field: Field,
    value: String,
    guessed: bool,
    label: Result<String, Message>,
}

struct Build<'a> {
    kind: &'a str,
    found: Vec<Found>,
    notes: Vec<Note>,
}

impl Build<'_> {
    fn add(&mut self, field: Field, value: String, guessed: bool, label: &Result<String, Message>) {
        match self
            .found
            .iter_mut()
            .find(|f| f.field == field && f.value == value)
        {
            Some(held) => held.guessed &= guessed,
            None => self.found.push(Found {
                field,
                value,
                guessed,
                label: label.clone(),
            }),
        }
    }

    fn note(&mut self, label: &Result<String, Message>, reason: Message) {
        self.notes.push(Note {
            label: label.clone(),
            reason,
        });
    }

    fn add_port(&mut self, value: &str, guessed: bool, label: &Result<String, Message>) {
        let port = digits(value)
            .then(|| value.parse::<u16>().ok())
            .flatten()
            .filter(|&port| port > 0);
        match port {
            Some(port) => self.add(Field::Port, port.to_string(), guessed, label),
            None => self.note(label, studio::PROJECT_CREDENTIAL_PASTE_REASON_PORT_ERROR),
        }
    }

    fn add_host(&mut self, raw: &str, guessed: bool, label: &Result<String, Message>) {
        let mut value = raw;
        if self.kind == "kafka" && value.contains(',') {
            let mut parts = value
                .split(',')
                .map(|p| p.trim_matches(is_space))
                .filter(|p| !p.is_empty());
            value = parts.next().unwrap_or_default();
            if parts.next().is_some() {
                self.note(
                    label,
                    studio::PROJECT_CREDENTIAL_PASTE_REASON_EXTRA_BROKERS_ERROR,
                );
            }
        }
        let split = BRACKETED_HOST
            .as_ref()
            .and_then(|p| p.captures(value))
            .or_else(|| HOST_PORT.as_ref().and_then(|p| p.captures(value)));
        if let Some(found) = split {
            value = found.get(1).map_or("", |m| m.as_str());
            if let Some(port) = found.get(2) {
                self.add_port(port.as_str(), guessed, label);
            }
        }
        if !value.is_empty() {
            self.add(Field::Host, value.to_owned(), guessed, label);
        }
    }

    /// Why a field cannot be used for this kind.
    fn unusable(&self, field: Field, value: &str) -> Option<Message> {
        let kind = self.kind;
        let aws_field = matches!(field, Field::Region | Field::Profile);
        if is_aws_kind(kind) {
            return (!aws_field)
                .then_some(studio::PROJECT_CREDENTIAL_PASTE_REASON_AWS_NO_SUCH_FIELD_ERROR);
        }
        if aws_field {
            return Some(studio::PROJECT_CREDENTIAL_PASTE_REASON_AWS_ONLY_ERROR);
        }
        if field == Field::AuthSource && kind != "mongodb" {
            return Some(studio::PROJECT_CREDENTIAL_PASTE_REASON_AUTH_SOURCE_MONGO_ERROR);
        }
        if field == Field::Database && kind == "kafka" {
            return Some(studio::PROJECT_CREDENTIAL_PASTE_REASON_KAFKA_NO_DATABASE_ERROR);
        }
        if matches!(field, Field::Host | Field::Database) && matches(&URI_LIKE, value) {
            return Some(studio::PROJECT_CREDENTIAL_PASTE_REASON_URI_ERROR);
        }
        if field == Field::Database && kind == "redis" && !digits(value) {
            return Some(studio::PROJECT_CREDENTIAL_PASTE_REASON_REDIS_DATABASE_ERROR);
        }
        None
    }

    fn take(&mut self, raw: Raw) {
        let field = match raw.slot {
            Slot::AwsSecret => {
                let reason = studio::PROJECT_CREDENTIAL_PASTE_REASON_AWS_KEYS_ERROR;
                return self.note(&raw.label, reason);
            }
            Slot::Schema => {
                let reason = studio::PROJECT_CREDENTIAL_PASTE_REASON_NO_SCHEMA_ERROR;
                return self.note(&raw.label, reason);
            }
            Slot::Field(field) => field,
        };
        if is_file_kind(self.kind) {
            return;
        }
        if let Some(reason) = self.unusable(field, &raw.value) {
            return self.note(&raw.label, reason);
        }
        let service = raw.label.as_ref().is_ok_and(|label| {
            let label = label.to_ascii_lowercase();
            label.starts_with("service") || label.starts_with("sid")
        });
        let guessed = raw.guessed || (field == Field::Database && service);
        match field {
            Field::Host => self.add_host(&raw.value, guessed, &raw.label),
            Field::Port => self.add_port(&raw.value, guessed, &raw.label),
            _ => self.add(field, raw.value, guessed, &raw.label),
        }
    }

    /// Nothing labelled: two words are username then password, one is a password.
    fn unlabelled(&mut self, lines: &[String]) -> bool {
        if is_aws_kind(self.kind) || is_file_kind(self.kind) {
            return false;
        }
        if !self.found.is_empty() || !self.notes.is_empty() {
            return false;
        }
        let words: Vec<&str> = match lines {
            [line] => line.split([' ', '\t']).filter(|w| !w.is_empty()).collect(),
            _ => lines.iter().map(String::as_str).collect(),
        };
        if words.iter().any(|w| w.contains(char::is_whitespace)) {
            return false;
        }
        let fields: &[Field] = match words.len() {
            1 => &[Field::Password],
            2 => &[Field::Username, Field::Password],
            _ => return false,
        };
        let label = Err(studio::PROJECT_CREDENTIAL_PASTE_LABEL_UNLABELLED_LABEL);
        for (field, word) in fields.iter().zip(words) {
            self.found.push(Found {
                field: *field,
                value: word.to_owned(),
                guessed: true,
                label: label.clone(),
            });
        }
        true
    }

    fn finish(self, unrecognised: usize) -> Paste {
        let mut fields: Vec<(Field, Vec<Candidate>)> = Vec::new();
        for found in self.found {
            let value = if found.field == Field::Password {
                let mut secret = Secret::default();
                secret.set(found.value);
                Value::Hidden(secret)
            } else {
                Value::Plain(found.value)
            };
            let candidate = Candidate {
                value,
                guessed: found.guessed,
                label: found.label,
            };
            match fields.iter_mut().find(|(field, _)| *field == found.field) {
                Some((_, list)) => list.push(candidate),
                None => fields.push((found.field, vec![candidate])),
            }
        }
        Paste {
            fields,
            notes: self.notes,
            unrecognised,
            too_long: false,
        }
    }
}

/// `kind` is the wire name of the connection kind.
pub fn parse(text: &str, kind: &str) -> Paste {
    if text.len() > MAX_PASTE_BYTES {
        return Paste {
            too_long: true,
            ..Paste::default()
        };
    }
    let lines = normalise(text);
    let mut build = Build {
        kind,
        found: Vec::new(),
        notes: Vec::new(),
    };
    let mut unrecognised = 0;
    let mut raws = Vec::new();
    for line in &lines {
        let before = raws.len();
        match client_of(line) {
            Some((prefix, rest, client)) => {
                if !prefix.is_empty() {
                    scan_line(prefix.trim_matches(is_space), &mut raws);
                }
                scan_cli(rest, client, &mut raws);
            }
            None => scan_line(line, &mut raws),
        }
        if raws.len() == before {
            unrecognised += 1;
        }
    }
    for raw in raws {
        build.take(raw);
    }
    if build.unlabelled(&lines) {
        unrecognised = 0;
    }
    build.finish(unrecognised)
}

#[cfg(test)]
mod tests;
