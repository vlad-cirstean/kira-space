//! App syntax tokens as a `gpui-component` highlight theme, plus the SQL capture renames.

use std::rc::Rc;

use anyhow::{Context as _, Result, bail};
use gpui::App;
use gpui_component::{
    highlighter::{HighlightThemeStyle, LanguageConfig, LanguageRegistry},
    theme::{Theme, ThemeMode},
};
use harness::Tokens;
use serde_json::{Value, json};

/// Captures `tree-sitter-sequel` emits that the library has no name for, and the name each takes.
const RENAMES: [(&str, &str); 5] = [
    ("@field", "@property"),
    ("@float", "@number"),
    ("@parameter", "@variable"),
    ("@conditional", "@keyword"),
    ("@storageclass", "@keyword"),
];

/// The grammar tags every literal `@string`, numbers included, and the string capture wins over the
/// number patterns below it. Keep strings that are not a plain number.
const STRING_ALL: &str = "(literal) @string";
const STRING_NOT_NUMBER: &str =
    "((literal) @string (#not-match? @string \"^[-+]?[0-9]*\\\\.?[0-9]*$\"))";

fn color(tokens: &Tokens, name: &str) -> Value {
    json!({ "color": tokens.hex(name) })
}

/// `--kira-syntax-*` mapped onto the library's highlight names.
pub(crate) fn highlight_style(tokens: &Tokens) -> Result<HighlightThemeStyle> {
    let c = |name| color(tokens, name);
    let value = json!({
        "editor.background": tokens.hex("bg"),
        "editor.foreground": tokens.hex("fg"),
        "editor.line_number": tokens.hex("fg-muted"),
        "editor.active_line_number": tokens.hex("fg"),
        "syntax": {
            "comment": c("syntax-comment"),
            "string": c("syntax-string"),
            "number": c("syntax-number"),
            "boolean": c("syntax-keyword"),
            "keyword": c("syntax-keyword"),
            "attribute": c("syntax-attribute"),
            "function": c("syntax-function"),
            "property": c("syntax-name"),
            "variable": c("syntax-name"),
            "type": c("syntax-name"),
            "operator": c("syntax-operator"),
            "punctuation": c("syntax-punctuation"),
        },
    });
    serde_json::from_value(value).context("highlight theme")
}

/// Registers `sql` with renamed captures, then installs the app highlight theme.
pub(crate) fn install(cx: &mut App) -> Result<()> {
    let style = highlight_style(cx.global::<Tokens>())?;
    let theme = Theme::global_mut(cx);
    let mut config = (*theme.dark_theme).clone();
    config.highlight = Some(style);
    theme.dark_theme = Rc::new(config);
    Theme::change(ThemeMode::Dark, None, cx);
    register_sql()
}

fn register_sql() -> Result<()> {
    let mut query = tree_sitter_sequel::HIGHLIGHTS_QUERY.to_owned();
    for (from, to) in RENAMES {
        if !query.contains(from) {
            bail!("capture {from} is gone from the sql highlights query; update the renames");
        }
        query = query.replace(from, to);
    }
    if !query.contains(STRING_ALL) {
        bail!("capture {STRING_ALL} is gone from the sql highlights query; update the narrowing");
    }
    let query = query.replace(STRING_ALL, STRING_NOT_NUMBER);
    let config = LanguageConfig::new(
        "sql",
        tree_sitter_sequel::LANGUAGE.into(),
        vec![],
        &query,
        "",
        "",
    );
    LanguageRegistry::singleton().register("sql", &config);
    Ok(())
}
