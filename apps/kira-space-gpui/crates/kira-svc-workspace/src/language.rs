//! The editor's language id of a file, from its name only.

use std::path::Path;

pub(crate) fn language_for(name: &str) -> &'static str {
    let path = Path::new(name);
    let base = path.file_name().unwrap_or_default();
    if base.eq_ignore_ascii_case("dockerfile") {
        return "dockerfile";
    }
    let extension = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    // A dot file is all extension to the editor's rule, and no extension to `Path`.
    let extension = match base.to_str().and_then(|base| base.strip_prefix('.')) {
        Some(rest) if extension.is_empty() && !rest.contains('.') => rest.to_lowercase(),
        _ => extension,
    };
    match extension.as_str() {
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "vue" | "svelte" | "html" | "htm" => "html",
        "json" | "jsonc" => "json",
        "java" => "java",
        "py" => "python",
        "go" => "go",
        "rs" => "rust",
        "css" => "css",
        "scss" => "scss",
        "less" => "less",
        "md" | "markdown" => "markdown",
        "yaml" | "yml" => "yaml",
        "xml" => "xml",
        "sh" | "bash" | "zsh" => "shell",
        "sql" => "sql",
        "ini" | "cfg" | "toml" => "ini",
        "graphql" | "gql" => "graphql",
        "proto" => "protobuf",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "m" | "mm" => "objective-c",
        "rb" => "ruby",
        "php" => "php",
        "pl" | "pm" => "perl",
        "lua" => "lua",
        _ => "plaintext",
    }
}
