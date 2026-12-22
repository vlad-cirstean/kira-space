//! App tokens to mermaid's `themeVariables`, the mapping of `diagramTheme.ts` and
//! `diagramRender.ts`, plus the variables merman needs that mermaid.js derives itself.

use harness::Tokens;
use serde_json::{Map, Value, json};

/// The app font; the hard-coded fonts in merman's output are rewritten to it too.
pub(crate) const FONT: &str = "Inter";

/// Mermaid's default locked keys plus the renderer's, so a diagram cannot override them.
const SECURE_KEYS: [&str; 11] = [
    "secure",
    "securityLevel",
    "startOnLoad",
    "maxTextSize",
    "suppressErrorRendering",
    "maxEdges",
    "theme",
    "themeVariables",
    "htmlLabels",
    "layout",
    "fontFamily",
];

/// Token names of the colours a theme takes.
pub(crate) struct Names {
    pub background: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub border: &'static str,
    pub surface: &'static str,
}

pub(crate) const DEFAULT: Names = Names {
    background: "bg",
    text: "fg",
    muted: "fg-muted",
    border: "border",
    surface: "bg-elevated",
};

/// A second theme that differs in every role, to show the colours follow.
pub(crate) const ALT: Names = Names {
    background: "bg-chrome",
    text: "warn",
    muted: "ok",
    border: "error",
    surface: "select",
};

const SERIES: [&str; 12] = [
    "cat-blue",
    "ok",
    "warn",
    "error",
    "state-on",
    "var-resolved",
    "cat-teal",
    "cat-violet",
    "cat-orange",
    "cat-magenta",
    "cat-olive",
    "cat-cyan",
];

pub(crate) fn site_config(tokens: &Tokens, names: &Names) -> Value {
    let color = |name: &str| tokens.hex(name);
    let (background, surface) = (color(names.background), color(names.surface));
    let (text, muted, border) = (color(names.text), color(names.muted), color(names.border));
    let series: Vec<String> = SERIES.iter().map(|n| color(n)).collect();

    let mut variables = Map::new();
    let mut set = |key: &str, value: Value| {
        variables.insert(key.to_owned(), value);
    };
    set("darkMode", json!(true));
    for key in ["primaryColor", "secondaryColor", "tertiaryColor"] {
        set(key, json!(surface));
    }
    set("primaryTextColor", json!(text));
    set("textColor", json!(text));
    set("primaryBorderColor", json!(border));
    set("lineColor", json!(muted));
    set("fontFamily", json!(FONT));
    set("fontSize", json!("13px"));
    // Edges outside subgraphs draw black, and notes are unreadable, without these.
    set("background", json!(background));
    set("compositeBackground", json!(background));
    set("noteTextColor", json!(text));
    set("noteBkgColor", json!(surface));
    set("noteBorderColor", json!(border));
    for (i, c) in series.iter().enumerate() {
        set(&format!("pie{}", i + 1), json!(c));
    }
    for key in ["pieStrokeColor", "pieOuterStrokeColor"] {
        set(key, json!(border));
    }
    for key in [
        "pieTitleTextColor",
        "pieSectionTextColor",
        "pieLegendTextColor",
    ] {
        set(key, json!(text));
    }

    json!({
        "startOnLoad": false,
        "securityLevel": "strict",
        "htmlLabels": false,
        "maxTextSize": crate::render::MAX_SOURCE_CHARS,
        "maxEdges": 500,
        "theme": "base",
        "fontFamily": FONT,
        "suppressErrorRendering": true,
        "secure": SECURE_KEYS,
        "themeVariables": variables,
    })
}
