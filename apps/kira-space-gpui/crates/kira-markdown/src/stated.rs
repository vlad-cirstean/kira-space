//! What a recording build states of content that draws no marks of its own: a table's rows and
//! cells, and a diagram's shapes and labels.

use gpui::{
    AnyElement, IntoElement as _, ParentElement as _, Role, SharedString, Styled as _, div, px,
};
use kira_ui::mark::{mark, text, unseen};
use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};

/// An unseen box over the block it speaks for.
fn over(children: Vec<AnyElement>) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .text_color(unseen())
        .children(children)
        .into_any_element()
}

fn find_tables<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    if matches!(node, Node::Table(_)) {
        out.push(node);
        return;
    }
    for child in node.children().into_iter().flatten() {
        find_tables(child, out);
    }
}

fn row(at: usize, row: &Node) -> AnyElement {
    let cells = row.children().into_iter().flatten().map(|cell| {
        let (id, role) = match at {
            0 => ("markdown-column-header", Role::ColumnHeader),
            _ => ("markdown-cell", Role::Cell),
        };
        mark(id, div().child(text(cell.to_string()))).role(role, SharedString::default())
    });
    mark("markdown-row", div().flex().children(cells))
        .role(Role::Row, SharedString::default())
        .into_any_element()
}

/// The tables of one block of markdown, the first row of each its header.
pub(crate) fn tables(source: &str) -> Option<AnyElement> {
    let tree = to_mdast(source, &ParseOptions::gfm()).ok()?;
    let mut found = Vec::new();
    find_tables(&tree, &mut found);
    if found.is_empty() {
        return None;
    }
    let tables = found.into_iter().map(|table| {
        let rows = table.children().into_iter().flatten().enumerate();
        let body = div()
            .flex()
            .flex_col()
            .children(rows.map(|(at, r)| row(at, r)));
        mark("markdown-table", body)
            .role(Role::Table, SharedString::default())
            .into_any_element()
    });
    Some(over(tables.collect()))
}

#[derive(Default)]
pub(crate) struct Shapes {
    bars: usize,
    slices: usize,
    labels: Vec<SharedString>,
}

impl Shapes {
    /// Reads the drawn SVG: a chart's bars, a pie's slices and every text.
    pub(crate) fn read(svg: &str) -> Self {
        let mut shapes = Self::default();
        let Ok(tree) = roxmltree::Document::parse(svg) else {
            return shapes;
        };
        for node in tree.descendants().filter(roxmltree::Node::is_element) {
            let class = node.attribute("class").unwrap_or_default();
            match node.tag_name().name() {
                "rect" => {
                    let plotted = node.ancestors().any(|a| {
                        a.attribute("class")
                            .is_some_and(|c| c.starts_with("bar-plot"))
                    });
                    shapes.bars += usize::from(plotted);
                }
                "path" => {
                    let slice = class.split_whitespace().any(|c| c == "pieCircle");
                    shapes.slices += usize::from(slice);
                }
                "text" => {
                    let said: String = node.descendants().filter_map(|n| n.text()).collect();
                    let said = said.trim();
                    if !said.is_empty() {
                        shapes.labels.push(said.to_owned().into());
                    }
                }
                _ => {}
            }
        }
        shapes
    }

    pub(crate) fn element(&self) -> AnyElement {
        let shape = |id: &'static str| mark(id, div().size(px(1.0))).into_any_element();
        let labels = self.labels.iter().map(|label| {
            mark("diagram-label", div().child(text(label.clone()))).into_any_element()
        });
        let parts = (0..self.bars)
            .map(|_| shape("diagram-bar"))
            .chain((0..self.slices).map(|_| shape("diagram-slice")))
            .chain(labels);
        over(parts.collect())
    }
}
