//! Markdown with Mermaid diagrams, for every screen that shows a document. Raw HTML and images
//! draw as their source, so showing a document loads nothing.

mod diagram;
mod render;
mod sanitize;
mod source;
mod stated;
mod view;

pub use diagram::{Diagram, DiagramReady};
pub use view::{Markdown, MarkdownEvent};

/// `text` with each line end of its running text made a break, as notes and briefs read.
pub fn hard_breaks(text: &str) -> String {
    source::hard_breaks(text)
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
