//! Markdown with Mermaid diagrams, for every screen that shows a document. Raw HTML and images
//! draw as their source and no link leaves the window, so showing a document loads nothing.

mod diagram;
mod render;
mod sanitize;
mod source;
mod view;

pub use diagram::{Diagram, DiagramReady};
pub use view::{Markdown, MarkdownEvent};

/// What a document is, which decides how its fences and links draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavour {
    /// An agent's proof step: Mermaid fences draw, links stay source text.
    Proof,
    /// A file read as a document: links are inert, a `#heading` link scrolls to its heading.
    Reading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Fills its parent and scrolls inside it.
    Pane,
    /// Takes the height of what it shows.
    Content,
}
