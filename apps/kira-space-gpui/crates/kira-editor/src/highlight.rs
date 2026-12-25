//! Highlighting the library's grammars do not give: the SQL query with the web's colours, and the
//! Redis command lines.

use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

use gpui::{Context, HighlightStyle, Window};
use gpui_component::highlighter::LanguageRegistry;
use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope,
};

/// Captures the SQL query emits that the theme has no name for, and the name each takes.
const RENAMES: [(&str, &str); 5] = [
    ("@field", "@property"),
    ("@float", "@number"),
    ("@parameter", "@variable"),
    ("@conditional", "@keyword"),
    ("@storageclass", "@keyword"),
];

/// The grammar tags every literal `@string`, numbers included, and that capture wins over the
/// number patterns below it.
const STRING_ALL: &str = "(literal) @string";
const STRING_NOT_NUMBER: &str =
    "((literal) @string (#not-match? @string \"^[-+]?[0-9]*\\\\.?[0-9]*$\"))";

fn sql_query(query: &str) -> String {
    let mut query = query.replace(STRING_ALL, STRING_NOT_NUMBER);
    for (from, to) in RENAMES {
        query = query.replace(from, to);
    }
    query
}

/// The SQL query as bundled, read once: the registry holds the renamed one after `register_sql`.
fn bundled_sql() -> Option<&'static str> {
    static BUNDLED: OnceLock<Option<String>> = OnceLock::new();
    let read = || LanguageRegistry::singleton().language("sql");
    BUNDLED
        .get_or_init(|| read().map(|config| config.highlights.to_string()))
        .as_deref()
}

/// Registers the bundled SQL grammar again with the renamed query.
pub(crate) fn register_sql() {
    let registry = LanguageRegistry::singleton();
    if let (Some(query), Some(mut config)) = (bundled_sql(), registry.language("sql")) {
        config.highlights = sql_query(query).into();
        registry.register("sql", &config);
    }
}

/// Registers the bundled JSON grammar again with `true`, `false` and `null` under `label`, the name
/// the theme colours as the web colours a JSON literal: unlike the other languages' keywords.
pub(crate) fn register_json() {
    let registry = LanguageRegistry::singleton();
    if let Some(mut config) = registry.language("json") {
        let query = config.highlights.replace("@boolean", "@label");
        config.highlights = query.replace("@constant.builtin", "@label").into();
        registry.register("json", &config);
    }
}

/// The theme names of Redis tokens: the first word of each `;` statement is its command.
fn redis_tokens(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let bytes = text.as_bytes();
    let (mut out, mut at, mut command) = (Vec::new(), 0, true);
    while at < bytes.len() {
        let start = at;
        let name = match bytes[at] {
            b';' => {
                command = true;
                at += 1;
                Some("punctuation")
            }
            quote @ (b'\'' | b'"') => {
                at += 1;
                while at < bytes.len() && bytes[at] != quote {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                Some("string")
            }
            b if b.is_ascii_whitespace() => {
                at += 1;
                None
            }
            b if !b.is_ascii_digit() => {
                while at < bytes.len()
                    && !(bytes[at].is_ascii_whitespace() || b"'\";".contains(&bytes[at]))
                {
                    at += 1;
                }
                std::mem::take(&mut command).then_some("keyword")
            }
            _ => {
                while at < bytes.len() && bytes[at].is_ascii_digit() {
                    at += 1;
                }
                if bytes.get(at) == Some(&b'.') && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
                {
                    at += 1;
                    while at < bytes.len() && bytes[at].is_ascii_digit() {
                        at += 1;
                    }
                }
                Some("number")
            }
        };
        if let Some(name) = name {
            out.push((start..at, name));
        }
    }
    out
}

#[derive(Default)]
struct Redis {
    tokens: Vec<(Range<usize>, &'static str)>,
}

impl InputHighlighter for Redis {
    fn language(&self) -> gpui::SharedString {
        "redis".into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.tokens = redis_tokens(&text.to_string());
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        // The runs cover `range` whole, plain ones between the tokens.
        let mut out = Vec::new();
        let mut at = range.start;
        let first = self.tokens.partition_point(|(t, _)| t.end <= range.start);
        for (token, name) in &self.tokens[first..] {
            if token.start >= range.end {
                break;
            }
            let (from, to) = (token.start.max(at), token.end.min(range.end));
            if from > at {
                out.push((at..from, HighlightStyle::default()));
            }
            if to > from {
                out.push((from..to, resolver.style(name).unwrap_or_default()));
                at = to;
            }
        }
        if at < range.end {
            out.push((at..range.end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// The runs of Redis command lines, as the editor colours them.
pub(crate) fn redis_styles(
    text: &str,
    resolver: &dyn HighlightStyleResolver,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let tokens = redis_tokens(text);
    Redis { tokens }.styles(&(0..text.len()), resolver)
}

pub(crate) fn redis_factory() -> InputHighlighterFactory {
    Rc::new(|_| Some(Box::new(Redis::default())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_heads_each_redis_statement() {
        let text = "SET k:1 'a;\\' b' 2.5; get k 7";
        let named: Vec<_> = redis_tokens(text)
            .into_iter()
            .map(|(range, name)| (&text[range], name))
            .collect();
        assert_eq!(
            named,
            [
                ("SET", "keyword"),
                ("'a;\\' b'", "string"),
                ("2.5", "number"),
                (";", "punctuation"),
                ("get", "keyword"),
                ("7", "number"),
            ]
        );
    }

    #[test]
    fn the_bundled_sql_query_still_has_the_captures_renamed() {
        let query = bundled_sql().expect("the grammar is bundled");
        for (from, _) in RENAMES {
            assert!(query.contains(from), "{from} is gone");
        }
        assert!(query.contains(STRING_ALL));
        register_sql();
    }
}
