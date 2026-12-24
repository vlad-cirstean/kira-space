//! A document's text made safe to draw, and cut where the view draws something of its own.

use std::collections::HashMap;

use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};

use crate::Flavour;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// Markdown for the text view. `slug` names the heading it starts with.
    Prose {
        text: String,
        slug: Option<String>,
    },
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

pub(crate) fn blocks(text: &str, flavour: Flavour) -> Vec<Block> {
    let (source, tree) = neutralise(text, flavour);
    let mut out = Vec::new();
    let mut seen = HashMap::new();
    let (mut from, mut heading) = (0, None);
    let prose = |from: usize, to: usize, slug: Option<String>, out: &mut Vec<Block>| {
        let text = source[from..to].trim_matches('\n');
        if !text.trim().is_empty() {
            out.push(Block::Prose {
                text: text.to_owned(),
                slug,
            });
        }
    };
    let children = tree.as_ref().and_then(Node::children);
    for node in children.into_iter().flatten() {
        let Some(position) = node.position() else {
            continue;
        };
        match node {
            Node::Code(code)
                if flavour == Flavour::Proof && code.lang.as_deref() == Some("mermaid") =>
            {
                prose(from, position.start.offset, heading.take(), &mut out);
                out.push(Block::Mermaid(code.value.clone()));
                from = position.end.offset;
            }
            Node::Heading(_) if flavour == Flavour::Reading => {
                prose(from, position.start.offset, heading.take(), &mut out);
                from = position.start.offset;
                heading = Some(slug(&node.to_string(), &mut seen));
            }
            _ => {}
        }
    }
    prose(from, source.len(), heading, &mut out);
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
    fn documents_are_cut_at_top_level_fences_and_headings() {
        let text = "a\n\n```mermaid\nflowchart LR\n```\n\n> ```mermaid\n> x\n> ```\n";
        let cut = blocks(text, Flavour::Proof);
        assert_eq!(cut.len(), 3);
        assert_eq!(cut[1], Block::Mermaid("flowchart LR".into()));

        let cut = blocks("# A b!\n\n## A b\n", Flavour::Reading);
        let slugs: Vec<_> = cut
            .iter()
            .filter_map(|block| match block {
                Block::Prose { slug, .. } => slug.clone(),
                Block::Mermaid(_) => None,
            })
            .collect();
        assert_eq!(slugs, ["a-b", "a-b-1"]);
    }
}
