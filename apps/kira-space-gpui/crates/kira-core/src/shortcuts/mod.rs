//! Key chords. The table is generated from the TypeScript one, which the web and the phone read.

// The generator writes one line per entry.
#[rustfmt::skip]
pub mod generated;

pub use generated::{MODULE_SHORTCUTS, SHORTCUTS, ShortcutId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// The key as the TypeScript table names it, `Return` or `F2`.
    pub key: &'static str,
    /// Cmd on macOS, Ctrl elsewhere.
    pub cmd_or_ctrl: bool,
    /// Control on every platform.
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Where a chord is live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    View,
    Tree,
    Grid,
    Form,
    Editor,
    List,
    Prompt,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub id: ShortcutId,
    pub scope: Scope,
    pub chord: Chord,
    /// Replaces `chord` on macOS.
    pub mac: Option<Chord>,
}
