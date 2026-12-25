//! What a recording build states of content that draws no marks of its own: a table's rows and
//! cells, and a diagram's shapes and labels.

use std::ops::Range;

use gpui::{
    AnyElement, AvailableSpace, Bounds, Entity, IntoElement as _, ParentElement as _, Role,
    SharedString, Styled as _, canvas, div, px, size,
};
use gpui_component::text::{CaretAffinity, TextViewState};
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

/// A link or heading of a read document: its role, its text and the source bytes of that text.
pub(crate) type Anchor = (Role, SharedString, Range<usize>);

fn find_anchors(node: &Node, out: &mut Vec<Anchor>) {
    let role = match node {
        Node::Link(_) => Some(Role::Link),
        Node::Heading(_) => Some(Role::Heading),
        _ => None,
    };
    let inner = node.children().and_then(|children| {
        let start = children.first()?.position()?.start.offset;
        let end = children.last()?.position()?.end.offset;
        Some(start..end)
    });
    if let (Some(role), Some(range)) = (role, inner) {
        out.push((role, node.to_string().into(), range));
    }
    for child in node.children().into_iter().flatten() {
        find_anchors(child, out);
    }
}

pub(crate) fn anchors(source: &str) -> Vec<Anchor> {
    let mut found = Vec::new();
    if let Ok(tree) = to_mdast(source, &ParseOptions::gfm()) {
        find_anchors(&tree, &mut found);
    }
    found
}

/// Unseen boxes where the text view painted `anchors`, so a click on one lands on the real text.
pub(crate) fn placed(state: Entity<TextViewState>, anchors: Vec<Anchor>) -> AnyElement {
    canvas(
        move |_, window, cx| {
            let state = state.read(cx);
            let spots = anchors
                .into_iter()
                .filter_map(|(role, name, range)| {
                    let from =
                        state.bounds_for_source_offset(range.start, CaretAffinity::Downstream)?;
                    let to = state.bounds_for_source_offset(range.end, CaretAffinity::Upstream)?;
                    let right = to.right().max(from.right() + px(1.0));
                    let bounds =
                        Bounds::from_corners(from.origin, gpui::point(right, from.bottom()));
                    Some((role, name, bounds))
                })
                .collect::<Vec<_>>();
            spots
                .into_iter()
                .map(|(role, name, bounds)| {
                    let id = match role {
                        Role::Link => "markdown-link",
                        _ => "markdown-heading",
                    };
                    let spot = div().w(bounds.size.width).h(bounds.size.height);
                    let mut element = mark(id, spot).role(role, name).into_any_element();
                    let space = size(
                        AvailableSpace::Definite(bounds.size.width),
                        AvailableSpace::Definite(bounds.size.height),
                    );
                    element.prepaint_as_root(bounds.origin, space, window, cx);
                    element
                })
                .collect::<Vec<_>>()
        },
        |_, elements, window, cx| {
            for mut element in elements {
                element.paint(window, cx);
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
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
            // The renderer names each scene group after what it draws.
            let group = node.attribute("id").unwrap_or_default();
            match node.tag_name().name() {
                "g" => {
                    shapes.bars += usize::from(group.contains("-plot-bar-plot-"));
                    shapes.slices += usize::from(group.contains("-slice-"));
                }
                "text" => {
                    let said: String = node
                        .descendants()
                        .filter(roxmltree::Node::is_text)
                        .filter_map(|n| n.text())
                        .collect();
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
