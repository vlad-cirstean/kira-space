use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::codicon;

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("tests.rs") {
            out.push(path);
        }
    }
}

/// The bodies of the functions named `*icon*` or `*glyph*` that return a name.
fn name_tables(source: &str) -> Vec<&str> {
    let head = Regex::new(r"(?m)^( *)(?:pub(?:\([a-z]+\))? )?fn \w*(?:icon|glyph)\w*\(").unwrap();
    head.captures_iter(source)
        .filter_map(|found| {
            let body = &source[found.get(0)?.start()..];
            let end = body.find(&format!("\n{}}}\n", &found[1]))?;
            let (signature, body) = body[..end].split_once('{')?;
            let returns = signature.split_once("->")?.1;
            (returns.contains("str") || returns.contains("TabIcon")).then_some(body)
        })
        .collect()
}

/// Every literal name the app hands to an icon has a codicon. A name built another way is caught
/// when it draws: `KiraIcon` logs it, which fails the UI spec.
#[test]
fn every_named_icon_is_a_codicon() {
    let calls = [
        r#"\bicon(?:\(|:)\s*(?:Some\()?\s*"([^"]*)""#,
        r#"\bNamed\(\s*"([^"]*)""#,
        r#"\b(?:button|tool|step)\(\s*"[^"]*",\s*"([^"]*)""#,
        r#"\bicon\(if [^{]*\{\s*"([^"]*)""#,
        r#"\bicon\(if [^{]*\{\s*"[^"]*"\s*\}\s*else\s*\{\s*"([^"]*)""#,
    ]
    .map(|pattern| Regex::new(pattern).unwrap());
    // In a name table: a match arm's value, or a branch that is only the name.
    let values =
        Regex::new(r#"(?:=>\s*\(?|\{\s*)"([a-z][a-z0-9-]*)"(?:\.into\(\))?\s*[,)}\n]"#).unwrap();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    sources(crates, &mut files);

    let mut used = BTreeMap::new();
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap();
        // Test modules at the end of a file name made-up icons.
        let source = source.split("\n#[cfg(test)]\nmod ").next().unwrap();
        let tables = name_tables(source);
        let found = calls
            .iter()
            .flat_map(|pattern| pattern.captures_iter(source))
            .chain(tables.iter().flat_map(|body| values.captures_iter(body)));
        for name in found {
            used.insert(name[1].to_owned(), file.display().to_string());
        }
    }

    assert!(used.len() > 80, "the scan found only {} names", used.len());
    let missing: Vec<_> = used
        .iter()
        .filter(|(name, _)| codicon(name).is_none())
        .collect();
    assert!(missing.is_empty(), "no codicon for {missing:#?}");
}
