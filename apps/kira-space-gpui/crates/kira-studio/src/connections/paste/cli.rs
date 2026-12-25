//! Client command lines: the flags of each known client.

use std::sync::LazyLock;

use kira_core::text::base_name;
use kira_i18n::messages::catalog::studio;
use regex::Regex;

use super::{Field, Raw, Slot, digits, pattern, scan_line};
use crate::shell_words;

#[derive(Clone, Copy)]
enum Flag {
    To(Field),
    /// The value must be attached (`-pSecret`, `--password=x`); a detached one is a prompt.
    Attached(Field),
    /// A bare `-p`: a number is the port, anything else a password, flagged guessed.
    PortOrPassword,
}

/// Each flag under all its spellings.
type Flags = &'static [(&'static [&'static str], Flag)];

const HOST: (&[&str], Flag) = (&["-h", "--host"], Flag::To(Field::Host));
const USER: (&[&str], Flag) = (&["-u", "--user"], Flag::To(Field::Username));
const DATABASE: (&[&str], Flag) = (&["-d", "--database"], Flag::To(Field::Database));
const UPPER_PORT: (&[&str], Flag) = (&["-P", "--port"], Flag::To(Field::Port));

const PG_FLAGS: Flags = &[
    (&["-U", "--username"], Flag::To(Field::Username)),
    HOST,
    (&["-p", "--port"], Flag::To(Field::Port)),
    (&["-d", "--dbname"], Flag::To(Field::Database)),
];
const MYSQL_FLAGS: Flags = &[
    USER,
    (&["-p", "--password"], Flag::Attached(Field::Password)),
    HOST,
    UPPER_PORT,
    (&["-D", "--database"], Flag::To(Field::Database)),
];
const MONGO_FLAGS: Flags = &[
    (&["-u", "--username"], Flag::To(Field::Username)),
    (&["-p", "--password"], Flag::To(Field::Password)),
    (&["--host"], Flag::To(Field::Host)),
    (&["--port"], Flag::To(Field::Port)),
    (&["--authenticationDatabase"], Flag::To(Field::AuthSource)),
];
const REDIS_FLAGS: Flags = &[
    (&["-h"], Flag::To(Field::Host)),
    (&["-p"], Flag::To(Field::Port)),
    (&["-a", "--pass"], Flag::To(Field::Password)),
    (&["--user"], Flag::To(Field::Username)),
    (&["-n"], Flag::To(Field::Database)),
];
const CLICKHOUSE_FLAGS: Flags = &[
    HOST,
    (&["--port"], Flag::To(Field::Port)),
    USER,
    (&["--password"], Flag::To(Field::Password)),
    DATABASE,
];
const KAFKA_FLAGS: Flags = &[(&["-b", "--bootstrap-server"], Flag::To(Field::Host))];
const DEFAULT_FLAGS: Flags = &[
    (&["-u", "--user", "--username"], Flag::To(Field::Username)),
    HOST,
    UPPER_PORT,
    DATABASE,
    (&["--password"], Flag::Attached(Field::Password)),
    (&["-p"], Flag::PortOrPassword),
];

pub(super) struct Client {
    flags: Flags,
    /// The fields of the first bare positionals.
    positional: &'static [Field],
    /// Flags whose value is no credential and must not read as a positional.
    skip: &'static [&'static str],
    /// `-X name=value` librdkafka properties.
    properties: bool,
}

const fn client(flags: Flags) -> Client {
    Client {
        flags,
        positional: &[],
        skip: &[],
        properties: false,
    }
}

const PSQL: Client = Client {
    positional: &[Field::Database, Field::Username],
    skip: &["-c", "-f", "-o", "-v", "-F", "-P", "-T", "-L", "-e"],
    ..client(PG_FLAGS)
};
const MYSQL: Client = Client {
    positional: &[Field::Database],
    skip: &["-e"],
    ..client(MYSQL_FLAGS)
};
const MONGO: Client = Client {
    skip: &["--eval"],
    ..client(MONGO_FLAGS)
};
const REDIS: Client = client(REDIS_FLAGS);
const CLICKHOUSE: Client = client(CLICKHOUSE_FLAGS);
const KCAT: Client = Client {
    properties: true,
    ..client(KAFKA_FLAGS)
};
const KAFKA_CONSUMER: Client = client(KAFKA_FLAGS);
const DEFAULT_CLIENT: Client = client(DEFAULT_FLAGS);

fn client_named(name: &str) -> Option<&'static Client> {
    Some(match name {
        "psql" | "pg_dump" => &PSQL,
        "mysql" | "mariadb" | "mysqldump" | "mysqlsh" => &MYSQL,
        "mongosh" | "mongo" => &MONGO,
        "redis-cli" => &REDIS,
        "clickhouse-client" | "clickhouse" => &CLICKHOUSE,
        "kcat" => &KCAT,
        "kafka-console-consumer" => &KAFKA_CONSUMER,
        _ => return None,
    })
}

static LEADING_ASSIGNS: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r#"^(?:(?-u:[A-Za-z_]\w*)=(?:"[^"]*"|'[^']*'|[^\s]*)[ \t]+)+"#));

/// A command line: its leading assignments, the rest, and the known client it runs. A line of bare
/// flags runs none.
pub(super) fn client_of(line: &str) -> Option<(&str, &str, Option<&'static Client>)> {
    let split = LEADING_ASSIGNS
        .as_ref()
        .and_then(|p| p.find(line))
        .map_or(0, |found| found.end());
    let (prefix, rest) = line.split_at(split);
    let word = rest.split(char::is_whitespace).next().unwrap_or_default();
    let name = base_name(word).to_lowercase();
    match client_named(&name) {
        Some(client) => Some((prefix, rest, Some(client))),
        None => rest.starts_with('-').then_some((prefix, rest, None)),
    }
}

// Bare operators end the command; the splitter keeps a quoted one inside its word.
const SHELL_OPERATORS: &[&str] = &["|", "||", "&", "&&", ";", ">", ">>", "<", "#"];

fn tokenize(text: &str) -> Vec<String> {
    // An unterminated quote reads to the end of the line: close it.
    let mut argv = ["", "'", "\""]
        .iter()
        .find_map(|tail| shell_words::split(&format!("{text}{tail}")).ok())
        .unwrap_or_default();
    if let Some(stop) = argv
        .iter()
        .position(|t| SHELL_OPERATORS.contains(&t.as_str()))
    {
        argv.truncate(stop);
    }
    argv
}

fn split_flag(token: &str) -> (&str, Option<&str>) {
    if token.starts_with("--") {
        return match token.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (token, None),
        };
    }
    let end = token
        .char_indices()
        .nth(2)
        .map_or(token.len(), |(at, _)| at);
    let (flag, value) = token.split_at(end);
    (flag, (!value.is_empty()).then_some(value))
}

/// One flag token; returns how many following tokens it took.
fn scan_flag(client: &Client, tokens: &[String], at: usize, out: &mut Vec<Raw>) -> usize {
    let (name, attached) = split_flag(&tokens[at]);
    let following = tokens.get(at + 1).map(String::as_str);
    if name == "-X" && client.properties {
        scan_line(attached.or(following).unwrap_or_default(), out);
        return usize::from(attached.is_none());
    }
    let Some((_, flag)) = client.flags.iter().find(|(held, _)| held.contains(&name)) else {
        return usize::from(client.skip.contains(&name) && attached.is_none());
    };
    let attached_only = !matches!(flag, Flag::To(_));
    let value = attached.or(following.filter(|_| !attached_only));
    if let Some(value) = value.filter(|v| !v.is_empty()) {
        let (field, guessed) = match *flag {
            Flag::To(field) | Flag::Attached(field) => (field, false),
            Flag::PortOrPassword if digits(value) => (Field::Port, false),
            Flag::PortOrPassword => (Field::Password, true),
        };
        out.push(Raw {
            slot: Slot::Field(field),
            value: value.to_owned(),
            guessed,
            label: Ok(name.to_owned()),
        });
    }
    usize::from(attached.is_none() && !attached_only)
}

pub(super) fn scan_cli(rest: &str, named: Option<&'static Client>, out: &mut Vec<Raw>) {
    let client = named.unwrap_or(&DEFAULT_CLIENT);
    let tokens = tokenize(rest);
    let mut positional = client.positional.iter();
    let mut at = usize::from(named.is_some());
    while at < tokens.len() {
        let token = &tokens[at];
        if token.starts_with('-') && token != "-" {
            at += scan_flag(client, &tokens, at, out);
        } else if let Some(field) = positional.next() {
            out.push(Raw {
                slot: Slot::Field(*field),
                value: token.clone(),
                guessed: true,
                label: Err(studio::PROJECT_CREDENTIAL_PASTE_LABEL_POSITIONAL_LABEL),
            });
        }
        at += 1;
    }
}
