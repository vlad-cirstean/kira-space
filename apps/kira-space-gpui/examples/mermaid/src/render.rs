//! Source text to a parsed SVG tree, off the UI thread.

use anyhow::{Context as _, Result, bail};
use merman::{MermaidConfig, Renderer};
use serde_json::Value;

use crate::{sanitize, theme};

/// The web renderer's limits, `diagramRender.ts`.
pub(crate) const MAX_SOURCE_CHARS: usize = 20_000;
const MAX_SVG_BYTES: usize = 2 << 20;

fn diagram(source: &str, config: Value) -> Result<String> {
    if source.chars().count() > MAX_SOURCE_CHARS {
        bail!("the diagram is longer than {MAX_SOURCE_CHARS} characters");
    }
    let renderer = Renderer::builder()
        .with_site_config(MermaidConfig::from_value(config))
        .build()
        .context("renderer")?;
    let output = renderer.render_svg(source)?;
    let svg = sanitize::strip(output.svg())?;
    sanitize::restyle(&svg, theme::FONT)
}

/// The SVG to draw for `source`. With `raw`, `source` is already SVG and skips the renderer and the
/// stripping, to show what the last gate refuses.
pub(crate) fn svg(source: &str, config: Value, raw: bool) -> Result<String> {
    let svg = if raw {
        source.to_owned()
    } else {
        diagram(source, config)?
    };
    if svg.len() > MAX_SVG_BYTES {
        bail!("the drawing is over {MAX_SVG_BYTES} bytes");
    }
    sanitize::refuse_external(&svg)?;
    Ok(svg)
}
