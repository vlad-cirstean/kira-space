//! The one extension vocabulary behind the bundle's document types, the open-path filter and the
//! default-app pane. Left out: html (system browser), prose, binaries, formats with no viewer. `ts`
//! also names MPEG-2 on macOS, which takes `public.text` only, so a machine that resolves video
//! reports `ts` unavailable.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Code,
    Data,
}

impl Group {
    pub const ALL: [Self; 2] = [Self::Code, Self::Data];

    pub fn id(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Data => "data",
        }
    }

    pub fn type_name(self) -> &'static str {
        match self {
            Self::Code => "Source code",
            Self::Data => "Data file",
        }
    }
}

/// An imported type, declared by the bundle itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import {
    pub conforms_to: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Lower case, no dot.
    pub ext: &'static str,
    pub group: Group,
    pub uti: &'static str,
    /// `None` for a type the system declares.
    pub import: Option<Import>,
}

const SOURCE: &str = "public.source-code";
const PLAIN: &str = "public.plain-text";

const fn system(ext: &'static str, group: Group, uti: &'static str) -> Entry {
    Entry {
        ext,
        group,
        uti,
        import: None,
    }
}

const fn imported(
    ext: &'static str,
    group: Group,
    uti: &'static str,
    conforms_to: &'static str,
    description: &'static str,
) -> Entry {
    Entry {
        ext,
        group,
        uti,
        import: Some(Import {
            conforms_to,
            description,
        }),
    }
}

/// A type of Kira's own, named after its extension.
macro_rules! own {
    ($ext:literal, $description:literal) => {
        imported(
            $ext,
            Group::Code,
            concat!("com.kirathecat.kira-space.", $ext),
            SOURCE,
            $description,
        )
    };
}

macro_rules! own_data {
    ($ext:literal, $description:literal) => {
        imported(
            $ext,
            Group::Data,
            concat!("com.kirathecat.kira-space.", $ext),
            PLAIN,
            $description,
        )
    };
}

use Group::{Code, Data};

pub const ENTRIES: &[Entry] = &[
    imported(
        "ts",
        Code,
        "com.microsoft.typescript",
        SOURCE,
        "TypeScript source",
    ),
    own!("tsx", "TypeScript JSX source"),
    own!("mts", "TypeScript module source"),
    own!("cts", "TypeScript CommonJS source"),
    system("js", Code, "com.netscape.javascript-source"),
    own!("jsx", "JavaScript JSX source"),
    own!("mjs", "JavaScript module source"),
    own!("cjs", "JavaScript CommonJS source"),
    own!("vue", "Vue single-file component"),
    own!("svelte", "Svelte component"),
    system("py", Code, "public.python-script"),
    imported("go", Code, "org.golang.go-source", SOURCE, "Go source"),
    own!("rs", "Rust source"),
    system("java", Code, "com.sun.java-source"),
    own!("kt", "Kotlin source"),
    own!("kts", "Kotlin script"),
    system("swift", Code, "public.swift-source"),
    system("c", Code, "public.c-source"),
    system("h", Code, "public.c-header"),
    system("cpp", Code, "public.c-plus-plus-source"),
    system("cc", Code, "public.c-plus-plus-source"),
    system("cxx", Code, "public.c-plus-plus-source"),
    system("hpp", Code, "public.c-plus-plus-header"),
    system("m", Code, "public.objective-c-source"),
    system("mm", Code, "public.objective-c-plus-plus-source"),
    system("rb", Code, "public.ruby-script"),
    system("php", Code, "public.php-script"),
    system("pl", Code, "public.perl-script"),
    own!("lua", "Lua source"),
    system("sh", Code, "public.shell-script"),
    system("bash", Code, "public.bash-script"),
    system("zsh", Code, "public.zsh-script"),
    own!("sql", "SQL source"),
    imported(
        "graphql",
        Code,
        "com.kirathecat.kira-space.graphql",
        SOURCE,
        "GraphQL source",
    ),
    imported(
        "gql",
        Code,
        "com.kirathecat.kira-space.graphql",
        SOURCE,
        "GraphQL source",
    ),
    own!("proto", "Protocol Buffers source"),
    system("css", Code, "public.css"),
    own!("scss", "SCSS source"),
    own!("less", "Less source"),
    system("md", Code, "net.daringfireball.markdown"),
    system("markdown", Code, "net.daringfireball.markdown"),
    system("json", Data, "public.json"),
    own_data!("jsonc", "JSON with comments"),
    own_data!("jsonl", "JSON lines"),
    imported(
        "ndjson",
        Data,
        "com.kirathecat.kira-space.jsonl",
        PLAIN,
        "JSON lines",
    ),
    system("yaml", Data, "public.yaml"),
    system("yml", Data, "public.yaml"),
    own_data!("toml", "TOML data"),
    system("xml", Data, "public.xml"),
    system("csv", Data, "public.comma-separated-values-text"),
    system("tsv", Data, "public.tab-separated-values-text"),
    own_data!("ini", "INI configuration"),
    own_data!("cfg", "Configuration file"),
    own_data!("conf", "Configuration file"),
    system("log", Data, "com.apple.log"),
];

pub fn by_group(group: Group) -> impl Iterator<Item = &'static Entry> {
    ENTRIES.iter().filter(move |entry| entry.group == group)
}

/// By extension, with or without the dot, any case.
pub fn lookup(ext: &str) -> Option<&'static Entry> {
    let ext = ext.strip_prefix('.').unwrap_or(ext).to_lowercase();
    ENTRIES.iter().find(|entry| entry.ext == ext)
}

pub fn supports(path: &Path) -> bool {
    // A file named by its extension alone has one too, as Go's `filepath.Ext` says.
    let name = path.file_name().and_then(|name| name.to_str());
    name.and_then(|name| name.rfind('.').map(|dot| &name[dot..]))
        .is_some_and(|ext| lookup(ext).is_some())
}

/// A group's distinct type ids in first-seen order.
pub fn utis(group: Group) -> Vec<&'static str> {
    let mut found = Vec::new();
    for entry in by_group(group) {
        if !found.contains(&entry.uti) {
            found.push(entry.uti);
        }
    }
    found
}

/// One imported type declaration: the extensions sharing a type id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub uti: &'static str,
    pub import: Import,
    pub extensions: Vec<&'static str>,
}

pub fn declarations() -> Vec<Declaration> {
    let mut found: Vec<Declaration> = Vec::new();
    for entry in ENTRIES {
        let Some(import) = entry.import else { continue };
        match found.iter_mut().find(|known| known.uti == entry.uti) {
            Some(known) => known.extensions.push(entry.ext),
            None => found.push(Declaration {
                uti: entry.uti,
                import,
                extensions: vec![entry.ext],
            }),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Go list as its source writes it: the bundle's type list is generated from that one.
    const GO: &str = include_str!("../../../../../apps/kira-space/internal/filetypes/filetypes.go");

    #[test]
    fn the_go_list_is_the_same() {
        let quoted = |line: &str| -> Vec<String> {
            line.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        };
        let mut theirs = Vec::new();
        for line in GO.lines().map(str::trim) {
            let group = if line.contains("GroupData") {
                "data"
            } else {
                "code"
            };
            let words = quoted(line);
            if line.starts_with("sys(\"") {
                theirs.push((words[0].clone(), group, words[1].clone(), None));
            } else if line.starts_with("imp(\"") {
                theirs.push((
                    words[0].clone(),
                    group,
                    words[1].clone(),
                    Some(words[2].clone()),
                ));
            } else if line.starts_with("own(\"") || line.starts_with("ownData(\"") {
                let group = if line.starts_with("ownData") {
                    "data"
                } else {
                    "code"
                };
                let uti = format!("com.kirathecat.kira-space.{}", words[0]);
                theirs.push((words[0].clone(), group, uti, Some(words[1].clone())));
            }
        }
        let ours: Vec<_> = ENTRIES
            .iter()
            .map(|entry| {
                (
                    entry.ext.to_owned(),
                    entry.group.id(),
                    entry.uti.to_owned(),
                    entry.import.map(|import| import.description.to_owned()),
                )
            })
            .collect();
        assert_eq!(ours, theirs);
    }
}
