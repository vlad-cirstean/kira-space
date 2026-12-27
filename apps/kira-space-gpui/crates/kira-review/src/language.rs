//! The editor language of a path, by its extension.

use kira_editor::EditorLanguage;

pub(crate) fn language(path: &str) -> EditorLanguage {
    let extension = path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("json" | "jsonc") => EditorLanguage::Json,
        Some("js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts") => {
            EditorLanguage::JavaScript
        }
        Some("yml" | "yaml") => EditorLanguage::Yaml,
        Some("md" | "markdown") => EditorLanguage::Markdown,
        Some("sql") => EditorLanguage::Sql,
        _ => EditorLanguage::Text,
    }
}
