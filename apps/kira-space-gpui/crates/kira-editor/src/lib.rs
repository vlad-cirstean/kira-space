//! The code editor over gpui-component's input and highlighter.

use gpui_component::highlighter::Language;

/// The languages a Kira editor highlights with a bundled grammar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorLanguage {
    #[default]
    Text,
    Sql,
    Json,
    JavaScript,
    Yaml,
    Markdown,
}

impl EditorLanguage {
    pub fn highlighter(self) -> Language {
        match self {
            Self::Text => Language::Plain,
            Self::Sql => Language::Sql,
            Self::Json => Language::Json,
            Self::JavaScript => Language::JavaScript,
            Self::Yaml => Language::Yaml,
            Self::Markdown => Language::Markdown,
        }
    }
}
