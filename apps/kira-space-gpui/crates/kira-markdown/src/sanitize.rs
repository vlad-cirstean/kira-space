//! Diagram text is untrusted and usvg loads the files an `<image href>` names, so merman's SVG is
//! rewritten before GPUI parses it: images and links go, then anything still reaching outside the
//! document is refused. CSS selectors usvg cannot read are dropped, and hard-coded fonts renamed.

use std::ops::Range;

use anyhow::{Result, bail};
use roxmltree::{Document, Node};

/// Elements that load or link to something: images go with their content, links are unwrapped.
const LOADERS: [&str; 2] = ["image", "feImage"];

fn parse(svg: &str) -> Result<Document<'_>> {
    Ok(Document::parse(svg)?)
}

/// The start and end tag of an element, as ranges of the source.
fn tags(svg: &str, node: Node) -> [Range<usize>; 2] {
    let range = node.range();
    let source = &svg[range.clone()];
    // A `>` inside an attribute value is not the end of the tag.
    let mut quote = None;
    let open = source
        .char_indices()
        .find(|&(_, c)| {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if q == c => quote = None,
                (None, '>') => return true,
                _ => {}
            }
            false
        })
        .map_or(source.len(), |(i, _)| i + 1);
    if source[..open].ends_with("/>") {
        return [range.clone(), range.end..range.end];
    }
    let close = source.rfind("</").unwrap_or(source.len());
    [
        range.start..range.start + open,
        range.start + close..range.end,
    ]
}

/// Removes `image` and `feImage` elements and unwraps `a`.
pub(crate) fn strip(svg: &str) -> Result<String> {
    let mut cut: Vec<Range<usize>> = Vec::new();
    for node in parse(svg)?.descendants().filter(Node::is_element) {
        let name = node.tag_name().name();
        if LOADERS.contains(&name) {
            cut.push(node.range());
        } else if name == "a" {
            cut.extend(tags(svg, node));
        }
    }
    cut.sort_by_key(|r| r.start);
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for range in cut {
        // A range inside one already removed starts before `at`.
        if range.start >= at {
            out.push_str(&svg[at..range.start]);
            at = range.end;
        }
    }
    out.push_str(&svg[at..]);
    Ok(out)
}

/// Refuses an SVG whose `href`s name anything outside itself: a `#fragment` or an inline
/// `data:` address is all it may hold.
pub(crate) fn refuse_references(svg: &str) -> Result<()> {
    for node in parse(svg)?.descendants().filter(Node::is_element) {
        for attribute in node.attributes() {
            let value = attribute.value();
            let inline = value.starts_with('#') || value.starts_with("data:");
            if attribute.name() == "href" && !inline {
                bail!("refused: the picture references {value}");
            }
        }
    }
    Ok(())
}

/// The last gate before usvg: no loader element and no reference out of the document.
pub(crate) fn refuse_external(svg: &str) -> Result<()> {
    for node in parse(svg)?.descendants().filter(Node::is_element) {
        let name = node.tag_name().name();
        if LOADERS.contains(&name) {
            bail!("refused: the diagram holds an <{name}> element");
        }
        for attribute in node.attributes() {
            if attribute.name() == "href" && !attribute.value().starts_with('#') {
                bail!("refused: the diagram references {}", attribute.value());
            }
        }
    }
    Ok(())
}

/// Drops the selectors holding `[...]`: usvg discards a whole rule over one, and hollow class
/// markers then draw filled.
fn filter_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selectors = &rest[..open];
        let mut depth = 0;
        let end = rest[open..]
            .find(|c| {
                depth += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .map_or(rest.len(), |i| open + i + 1);
        let block = &rest[open..end];
        if selectors.trim_start().starts_with('@') {
            out.push_str(selectors);
            out.push_str(block);
        } else {
            let kept: Vec<&str> = selectors.split(',').filter(|s| !s.contains('[')).collect();
            if !kept.is_empty() {
                out.push_str(&kept.join(","));
                out.push_str(block);
            }
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Filters every `<style>` and points every `font-family` at `font`.
pub(crate) fn restyle(svg: &str, font: &str) -> Result<String> {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for node in parse(svg)?.descendants() {
        if node.is_text() && node.parent().is_some_and(|p| p.has_tag_name_local("style")) {
            let css = fonts_in_css(&filter_css(node.text().unwrap_or_default()), font);
            // The parser hands out unescaped text, so it goes back in a CDATA section.
            edits.push((node.range(), format!("<![CDATA[{css}]]>")));
        }
        for attribute in node.attributes() {
            match attribute.name() {
                "font-family" => edits.push((attribute.range_value(), font.to_owned())),
                "style" => {
                    let style = fonts_in_css(attribute.value(), font);
                    edits.push((attribute.range_value(), escape(&style)));
                }
                _ => {}
            }
        }
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    Ok(out)
}

trait LocalName {
    fn has_tag_name_local(&self, name: &str) -> bool;
}

impl LocalName for Node<'_, '_> {
    fn has_tag_name_local(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Rewrites the value of each `font-family` declaration.
fn fonts_in_css(css: &str, font: &str) -> String {
    const KEY: &str = "font-family:";
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find(KEY) {
        let value = &rest[at + KEY.len()..];
        let end = value.find([';', '}', '!']).unwrap_or(value.len());
        out.push_str(&rest[..at + KEY.len()]);
        out.push_str(font);
        rest = &value[end..];
    }
    out.push_str(rest);
    out
}
