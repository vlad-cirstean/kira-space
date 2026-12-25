//! Diagram source to the SVG to draw, off the UI thread: the limits, keys and colours of the web
//! renderer, plus the variables merman needs that mermaid.js derives itself.

use anyhow::{Context as _, Result};
use kira_ui::tokens::{Colour, colours};
use merman::{MermaidConfig, Renderer};
use serde_json::{Map, Value, json};

use crate::sanitize;

const MAX_SOURCE_CHARS: usize = 20_000;
const MAX_SVG_BYTES: usize = 2 << 20;
/// The app font; the hard-coded fonts in merman's output are rewritten to it too.
const FONT: &str = "Inter";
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
const SERIES: [Colour; 12] = [
    colours::CAT_BLUE,
    colours::OK,
    colours::WARN,
    colours::ERROR,
    colours::STATE_ON,
    colours::VAR_RESOLVED,
    colours::CAT_TEAL,
    colours::CAT_VIOLET,
    colours::CAT_ORANGE,
    colours::CAT_MAGENTA,
    colours::CAT_OLIVE,
    colours::CAT_CYAN,
];

/// Why a diagram source gave no picture.
#[derive(Debug)]
pub enum Failure {
    /// Over the source or drawing limit.
    TooLarge,
    Invalid(anyhow::Error),
}

fn site_config() -> Value {
    let (surface, background) = (colours::BG_ELEVATED.hex(), colours::BG.hex());
    let (text, muted) = (colours::FG.hex(), colours::FG_MUTED.hex());
    let border = colours::BORDER.hex();
    let series: Vec<String> = SERIES.iter().map(|colour| colour.hex()).collect();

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
    for (i, colour) in series.iter().enumerate() {
        set(&format!("pie{}", i + 1), json!(colour));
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
    set(
        "xyChart",
        json!({
            "backgroundColor": "transparent",
            "titleColor": text,
            "xAxisLabelColor": muted,
            "xAxisTitleColor": text,
            "xAxisTickColor": border,
            "xAxisLineColor": border,
            "yAxisLabelColor": muted,
            "yAxisTitleColor": text,
            "yAxisTickColor": border,
            "yAxisLineColor": border,
            "plotColorPalette": series.join(","),
        }),
    );

    json!({
        "startOnLoad": false,
        "securityLevel": "strict",
        "htmlLabels": false,
        "maxTextSize": MAX_SOURCE_CHARS,
        "maxEdges": 500,
        "theme": "base",
        "fontFamily": FONT,
        "suppressErrorRendering": true,
        "secure": SECURE_KEYS,
        "themeVariables": variables,
    })
}

fn draw(source: &str) -> Result<String> {
    let renderer = Renderer::builder()
        .with_site_config(MermaidConfig::from_value(site_config()))
        .build()
        .context("renderer")?;
    let output = renderer.render_svg(source)?;
    let svg = sanitize::strip(output.svg())?;
    sanitize::restyle(&svg, FONT)
}

/// The SVG of `source`, holding no reference out of itself.
pub(crate) fn svg(source: &str) -> Result<String, Failure> {
    if source.chars().count() > MAX_SOURCE_CHARS {
        return Err(Failure::TooLarge);
    }
    let svg = draw(source).map_err(Failure::Invalid)?;
    if svg.len() > MAX_SVG_BYTES {
        return Err(Failure::TooLarge);
    }
    sanitize::refuse_external(&svg).map_err(Failure::Invalid)?;
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Diagram text is untrusted: it must neither reach a file nor repaint itself.
    #[test]
    fn a_diagram_cannot_load_files_or_override_the_theme() {
        let image = "flowchart LR\n  A@{ img: \"/etc/hostname\", label: \"local file\" } --> B\n";
        let svg = svg(image).unwrap();
        assert!(!svg.contains("<image") && !svg.contains("/etc/hostname"));
        assert!(svg.contains("local file"));

        let other = colours::CAT_MAGENTA.hex();
        let init = format!(
            "%%{{{{init: {{'theme':'forest','themeVariables':{{'primaryColor':'{other}'}}}}}}}}%%\n\
             flowchart LR\n  A --> B\n"
        );
        let svg = super::svg(&init).unwrap();
        assert!(!svg.to_lowercase().contains(&other));
        assert!(svg.contains(&colours::BG_ELEVATED.hex()));
    }

    #[test]
    fn every_diagram_kind_draws_in_the_theme_colours() {
        let (fill, line) = (colours::BG_ELEVATED.hex(), colours::FG_MUTED.hex());
        let (text, border) = (colours::FG.hex(), colours::BORDER.hex());
        let all = [&fill, &line, &text];
        // Mermaid draws sequence lifelines in the border colour. The journey chart colours its
        // sections from a scale of its own.
        for (source, roles) in [
            (
                "flowchart TD\n  A --> B{Ok?}\n  subgraph s [Store]\n    B -->|yes| C[(Db)]\n  end\n",
                &all[..],
            ),
            (
                "sequenceDiagram\n  C->>+S: Open\n  Note over C,S: Checked\n  S-->>-C: Ready\n",
                &[&fill, &border, &text][..],
            ),
            (
                "classDiagram\n  class Adapter {\n    <<interface>>\n    +Connect() error\n  }\n  Adapter <|.. Postgres\n",
                &all[..],
            ),
            (
                "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Running: start\n  note right of Idle\n    Waits\n  end note\n",
                &all[..],
            ),
            (
                "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  CUSTOMER {\n    int id PK\n  }\n",
                &all[..],
            ),
            (
                "journey\n  title Day\n  section Morning\n    Connect: 5: Analyst\n",
                &[&text][..],
            ),
        ] {
            let drawn = svg(source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
            let drawn = drawn.to_lowercase();
            for colour in roles {
                assert!(
                    drawn.contains(colour.as_str()),
                    "{colour} missing: {source}"
                );
            }
        }
        let bad = svg("flowchart TD\n  A[unclosed --> B\n");
        assert!(matches!(bad, Err(Failure::Invalid(_))));
    }

    #[test]
    fn an_svg_reaching_outside_is_refused() {
        for svg in [
            r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="/etc/hostname"/></svg>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><use href="other.svg#a"/></svg>"#,
        ] {
            assert!(sanitize::refuse_external(svg).is_err(), "{svg}");
        }
    }
}
