//! Redis commands: lint and completion. Statements end at `;`, not at a line break.

use kira_editor::{Completion, CompletionKind, Completions};
use kira_i18n::messages::catalog::studio;
use kira_studio::sql::Problem;

use kira_studio::beautify::shell;

/// The command and its arity, which is what nobody remembers.
const COMMANDS: &[(&str, &str)] = &[
    ("GET", "GET key"),
    ("SET", "SET key value"),
    ("SETEX", "SETEX key seconds value"),
    ("DEL", "DEL key [key ...]"),
    ("EXISTS", "EXISTS key [key ...]"),
    ("EXPIRE", "EXPIRE key seconds"),
    ("TTL", "TTL key"),
    ("KEYS", "KEYS pattern"),
    ("SCAN", "SCAN cursor [MATCH pattern] [COUNT count]"),
    ("TYPE", "TYPE key"),
    ("PERSIST", "PERSIST key"),
    ("RENAME", "RENAME key newkey"),
    ("INCR", "INCR key"),
    ("DECR", "DECR key"),
    ("HGET", "HGET key field"),
    ("HSET", "HSET key field value [field value ...]"),
    ("HGETALL", "HGETALL key"),
    ("HDEL", "HDEL key field [field ...]"),
    ("LPUSH", "LPUSH key value [value ...]"),
    ("RPUSH", "RPUSH key value [value ...]"),
    ("LRANGE", "LRANGE key start stop"),
    ("SADD", "SADD key member [member ...]"),
    ("SMEMBERS", "SMEMBERS key"),
    ("ZADD", "ZADD key score member [score member ...]"),
    ("ZRANGE", "ZRANGE key start stop [WITHSCORES]"),
    ("PING", "PING"),
];

pub(super) fn problems(text: &str) -> Vec<Problem> {
    let mut i = 0;
    while let Some(quote) = text[i..].find(['\'', '"']) {
        let start = i + quote;
        let Some(end) = shell::string_end(text, start) else {
            return vec![Problem::error(
                start..text.len(),
                studio::CONSOLE_LINT_UNTERMINATED_QUOTE_ERROR,
            )];
        };
        i = end;
    }
    let mut offset = 0;
    let mut problems = Vec::new();
    for statement in text.split(';') {
        if statement.lines().filter(|l| !l.trim().is_empty()).count() > 1 {
            problems.push(
                Problem::error(
                    offset..offset + statement.len(),
                    studio::CONSOLE_LINT_NEWLINE_SEPARATED_ERROR,
                )
                .warning(),
            );
        }
        offset += statement.len() + 1;
    }
    problems
}

/// Commands, where a statement starts.
pub(super) fn completion(text: &str, offset: usize) -> Option<Completions> {
    let head = text.get(..offset)?;
    let from = head
        .rfind(|c: char| c.is_whitespace() || c == ';')
        .map_or(0, |at| {
            at + head[at..].chars().next().map_or(1, char::len_utf8)
        });
    let before = head[..from].trim_end();
    if from == offset || !(before.is_empty() || before.ends_with(';')) {
        return None;
    }
    Some(Completions {
        from,
        options: COMMANDS
            .iter()
            .map(|(name, hint)| Completion {
                label: (*name).to_owned(),
                insert: None,
                detail: Some((*hint).to_owned()),
                kind: Some(CompletionKind::Keyword),
                boost: 0,
                snippet: false,
            })
            .collect(),
        incomplete: false,
    })
}
