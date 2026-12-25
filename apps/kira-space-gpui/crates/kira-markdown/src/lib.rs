//! Markdown with Mermaid diagrams, for every screen that shows a document. Raw HTML and images
//! draw as their source, so showing a document loads nothing.

mod diagram;
mod render;
mod sanitize;
mod source;
mod stated;
mod view;

pub use diagram::{Diagram, DiagramReady};
pub use render::Failure as DiagramFailure;
pub use source::Block;
pub use view::{Markdown, MarkdownEvent, heading_scale};

/// `text` with each line end of its running text made a break, as notes and briefs read.
pub fn hard_breaks(text: &str) -> String {
    source::hard_breaks(text)
}

/// A proof step's Markdown, escaped and cut as the view draws it. Never a [`Block::Document`].
pub fn proof_blocks(text: &str) -> Vec<Block> {
    source::blocks(text, Flavour::Proof)
}

/// The sanitised SVG of a Mermaid source in the app's colours. Slow: call off the UI thread.
pub fn diagram_svg(source: &str) -> Result<String, DiagramFailure> {
    render::svg(source)
}

/// Refuses an SVG that names a file or an address; inline `data:` pictures pass.
pub fn refuse_references(svg: &str) -> anyhow::Result<()> {
    sanitize::refuse_references(svg)
}

/// What a document is, which decides how its fences and links draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    /// An agent's proof step: Mermaid fences draw, links stay source text.
    Proof,
    /// A file read as a document: links are inert, a `#heading` link scrolls to its heading.
    Reading,
    /// A note, handover or brief: a web link opens on Cmd or Ctrl+click.
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Fills its parent and scrolls inside it.
    Pane,
    /// Takes the height of what it shows.
    Content,
}
