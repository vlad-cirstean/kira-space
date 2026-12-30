//! A document's text made safe to draw, and cut where the view draws something of its own.

use std::collections::HashMap;
use std::ops::Range;

use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};

use crate::Flavour;

/// A run of a document that draws on its own.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    /// Markdown for one text view.
    Prose(String),
    /// A whole document read in one view, so references and footnotes resolve. Each heading has
    /// its slug and its bytes in `text`.
    Document {
        text: String,
        headings: Vec<(String, Range<usize>)>,
    },
    /// One table, as wide as its content.
    Table(String),
    Mermaid(String),
}

/// Byte offsets where a backslash turns a node back into text.
fn escapes(node: &Node, source: &str, flavour: Flavour, out: &mut Vec<usize>) {
    if let Some(position) = node.position() {
        let (start, end) = (position.start.offset, position.end.offset);
        let first = |marks: &[char]| source[start..end].find(marks).map(|i| start + i);
        match node {
            Node::Html(_) => out.extend(
                source[start..end]
                    .match_indices('<')
                    .map(|(i, _)| start + i),
            ),
            Node::Image(_) | Node::ImageReference(_) => out.extend(first(&['['])),
            Node::Link(_) | Node::LinkReference(_) | Node::Definition(_)
                if flavour == Flavour::Proof =>
            {
                // A bare address has neither mark and stays; the view draws no link for it.
                if source[start..end].starts_with(['[', '<']) {
                    out.push(start);
                }
            }
            _ => {}
        }
    }
    for child in node.children().into_iter().flatten() {
        escapes(child, source, flavour, out);
    }
}

/// Escapes until nothing is left to escape: text freed from an HTML block can hold an image.
fn neutralise(text: &str, flavour: Flavour) -> (String, Option<Node>) {
    let mut source = text.to_owned();
    loop {
        // Only MDX fails to parse.
        let Ok(tree) = to_mdast(&source, &ParseOptions::gfm()) else {
            return (source, None);
        };
        let mut at = Vec::new();
        escapes(&tree, &source, flavour, &mut at);
        at.retain(|&i| !is_escaped(&source, i));
        at.sort_unstable();
        at.dedup();
        if at.is_empty() {
            return (source, Some(tree));
        }
        for i in at.into_iter().rev() {
            source.insert(i, '\\');
        }
    }
}

fn is_escaped(source: &str, at: usize) -> bool {
    source[..at]
        .bytes()
        .rev()
        .take_while(|&b| b == b'\\')
        .count()
        % 2
        == 1
}

/// GitHub's heading slugs, numbered when two headings share one.
fn slug(heading: &str, seen: &mut HashMap<String, usize>) -> String {
    let kept: String = heading
        .to_lowercase()
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '-')
        .collect();
    let joined = kept
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if joined.is_empty() {
        "section".to_owned()
    } else {
        joined
    };
    let count = seen.entry(base.clone()).or_default();
    let slug = match *count {
        0 => base,
        n => format!("{base}-{n}"),
    };
    *count += 1;
    slug
}

/// Byte offsets of the line ends inside running text.
fn soft_breaks(node: &Node, source: &str, out: &mut Vec<usize>) {
    if let (Node::Text(_), Some(position)) = (node, node.position()) {
        let (start, end) = (position.start.offset, position.end.offset);
        out.extend(
            source[start..end]
                .match_indices('\n')
                .map(|(i, _)| start + i),
        );
    }
    for child in node.children().into_iter().flatten() {
        soft_breaks(child, source, out);
    }
}

/// `text` with every line end of its running text made a break, as notes read.
pub(crate) fn hard_breaks(text: &str) -> String {
    let Ok(tree) = to_mdast(text, &ParseOptions::gfm()) else {
        return text.to_owned();
    };
    let mut at = Vec::new();
    soft_breaks(&tree, text, &mut at);
    at.sort_unstable();
    at.dedup();
    let mut out = text.to_owned();
    for i in at.into_iter().rev() {
        if !is_escaped(text, i) {
            out.insert(i, '\\');
        }
    }
    out
}

/// The lines `text` draws, block by block: what a spec reads of it.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::new();
    if let Ok(tree) = to_mdast(text, &ParseOptions::gfm()) {
        lines(&tree, &mut out);
    }
    out.truncate(out.trim_end().len());
    out
}

pub(crate) fn lines(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => out.push_str(&t.value.replace('\n', " ")),
        Node::InlineCode(code) => out.push_str(&code.value),
        Node::Code(code) => out.push_str(&code.value),
        Node::Break(_) => out.push('\n'),
        _ => {
            for child in node.children().into_iter().flatten() {
                lines(child, out);
            }
        }
    }
    let block = matches!(
        node,
        Node::Paragraph(_) | Node::Heading(_) | Node::Code(_) | Node::TableCell(_)
    );
    if block {
        out.push('\n');
    }
}

/// What a text view shapes apart from the lines of [`plain`]: the runs on each side of an inline
/// code, which it boxes on its own, and the language a code block is labelled with.
pub(crate) fn apart(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(tree) = to_mdast(text, &ParseOptions::gfm()) {
        runs(&tree, &mut out);
    }
    out
}

fn runs(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Code(code) => out.extend(code.lang.clone()),
        Node::Paragraph(_) | Node::Heading(_) | Node::TableCell(_) => {
            let mut line = vec![String::new()];
            split_at_code(node, &mut line);
            if line.len() > 1 {
                out.extend(line);
            }
        }
        _ => {
            for child in node.children().into_iter().flatten() {
                runs(child, out);
            }
        }
    }
}

/// The text of `node`, cut before and after each inline code.
fn split_at_code(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::InlineCode(code) => out.extend([code.value.clone(), String::new()]),
        Node::Text(t) => {
            if let Some(last) = out.last_mut() {
                last.push_str(&t.value.replace('\n', " "));
            }
        }
        Node::Break(_) => out.push(String::new()),
        _ => {
            for child in node.children().into_iter().flatten() {
                split_at_code(child, out);
            }
        }
    }
}

fn headings(node: &Node, seen: &mut HashMap<String, usize>, out: &mut Vec<(String, Range<usize>)>) {
    if let (Node::Heading(_), Some(position)) = (node, node.position()) {
        let range = position.start.offset..position.end.offset;
        out.push((slug(&node.to_string(), seen), range));
    }
    for child in node.children().into_iter().flatten() {
        headings(child, seen, out);
    }
}

pub(crate) fn blocks(text: &str, flavour: Flavour) -> Vec<Block> {
    let (source, tree) = neutralise(text, flavour);
    if flavour != Flavour::Proof {
        let mut found = Vec::new();
        if let Some(tree) = &tree {
            headings(tree, &mut HashMap::new(), &mut found);
        }
        return match source.trim().is_empty() {
            true => Vec::new(),
            false => vec![Block::Document {
                text: source,
                headings: found,
            }],
        };
    }
    let mut out = Vec::new();
    let mut from = 0;
    let prose = |from: usize, to: usize, out: &mut Vec<Block>| {
        let text = source[from..to].trim_matches('\n');
        if !text.trim().is_empty() {
            out.push(Block::Prose(text.to_owned()));
        }
    };
    let children = tree.as_ref().and_then(Node::children);
    for node in children.into_iter().flatten() {
        let Some(position) = node.position() else {
            continue;
        };
        let (start, end) = (position.start.offset, position.end.offset);
        let own = match node {
            Node::Code(code) if code.lang.as_deref() == Some("mermaid") => {
                Block::Mermaid(code.value.clone())
            }
            Node::Table(_) => Block::Table(source[start..end].to_owned()),
            _ => continue,
        };
        prose(from, start, &mut out);
        out.push(own);
        from = end;
    }
    prose(from, source.len(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prose(text: &str, flavour: Flavour) -> String {
        neutralise(text, flavour).0
    }

    #[test]
    fn nothing_that_loads_or_leaves_survives() {
        let proof = |text| prose(text, Flavour::Proof);
        assert_eq!(proof("a <b>c</b>"), "a \\<b>c\\</b>");
        assert_eq!(proof("![x](http://h/a.png)"), "!\\[x](http://h/a.png)");
        // The block's inside is markdown once its tags are text.
        assert_eq!(
            proof("<div>\n![x](a.png)\n</div>"),
            "\\<div>\n!\\[x](a.png)\n\\</div>"
        );
        assert_eq!(proof("[t](u) <http://h>"), "\\[t](u) \\<http://h>");
        assert_eq!(prose("[t](u)", Flavour::Reading), "[t](u)");
        assert_eq!(proof("`<b>` and \\<i>"), "`<b>` and \\<i>");
    }

    #[test]
    fn proof_is_cut_at_top_level_fences_and_tables_and_a_read_document_stays_whole() {
        let text =
            "a\n\n```mermaid\nflowchart LR\n```\n\n> ```mermaid\n> x\n> ```\n\n|a|\n|-|\n|b|\n";
        let cut = blocks(text, Flavour::Proof);
        assert_eq!(cut.len(), 4);
        assert_eq!(cut[1], Block::Mermaid("flowchart LR".into()));
        assert_eq!(cut[3], Block::Table("|a|\n|-|\n|b|".into()));

        let text = "# A b!\n\n[t][r]\n\n## A b\n\n[r]: http://h\n";
        let cut = blocks(text, Flavour::Reading);
        let [
            Block::Document {
                text: whole,
                headings,
            },
        ] = cut.as_slice()
        else {
            panic!("one view, got {cut:?}");
        };
        assert_eq!(whole, text);
        let slugs: Vec<_> = headings.iter().map(|(slug, _)| slug.as_str()).collect();
        assert_eq!(slugs, ["a-b", "a-b-1"]);
        assert_eq!(&whole[headings[1].1.clone()], "## A b");
    }
}
