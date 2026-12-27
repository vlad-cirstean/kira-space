//! What a recording build states of content that draws no marks of its own: a table's rows and
//! cells, and a diagram's shapes and labels.

use kira_core::external;
use kira_ui::scale::BODY_LINE;
use kira_ui::scale::DIAGRAM_LABEL_ROOM;
use kira_ui::scale::HAIRLINE;
use kira_ui::style::TextSize;
use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Div, Entity, FontWeight, IntoElement as _, ParentElement as _, Pixels,
    Point, Role, SharedString, Size, Styled as _, canvas, div, point, px, size,
};
use gpui_component::text::{CaretAffinity, TextViewState};
use kira_ui::mark::{mark, text, unseen};
use kira_ui::roots::roots_at;
use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};

use crate::source::lines;

/// Unseen text over the block it speaks for.
fn over() -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .text_color(unseen())
}

fn parsed(source: &str) -> Option<Node> {
    to_mdast(source, &ParseOptions::gfm()).ok()
}

/// The source bytes of what `node` holds, without its own marks.
fn inner(node: &Node) -> Option<Range<usize>> {
    let children = node.children()?;
    let start = children.first()?.position()?.start.offset;
    let end = children.last()?.position()?.end.offset;
    Some(start..end)
}

/// `spots`, built from where `state` last painted `ranges`. The view's text paints after the spots
/// are laid out, so a frame that moved it draws once more.
fn following(
    state: Entity<TextViewState>,
    ranges: Vec<Range<usize>>,
    spots: impl gpui::IntoElement,
) -> AnyElement {
    let read = move |cx: &App| {
        let state = state.read(cx);
        let at = ranges.iter().map(|range| painted(state, range));
        at.collect::<Vec<_>>()
    };
    let settle = canvas(
        {
            let read = read.clone();
            move |_, _, cx| read(cx)
        },
        move |_, used, window, cx| {
            if read(cx) != used {
                let view = window.current_view();
                cx.defer(move |cx| cx.notify(view));
            }
        },
    );
    over()
        .child(spots)
        .child(settle.absolute().size_0())
        .into_any_element()
}

/// Where the text view painted the source bytes `range`, up to the end of its last line.
fn painted(state: &TextViewState, range: &Range<usize>) -> Option<Bounds<Pixels>> {
    let from = state.bounds_for_source_offset(range.start, CaretAffinity::Downstream)?;
    let to = state.bounds_for_source_offset(range.end, CaretAffinity::Upstream)?;
    let right = to.right().max(from.right() + px(HAIRLINE));
    Some(Bounds::from_corners(
        from.origin,
        point(right, from.bottom()),
    ))
}

/// One table drawn by `state`: its rows and cells as boxes where the cells' text was painted, the
/// first row its header.
pub(crate) fn table(state: Entity<TextViewState>, source: &str) -> AnyElement {
    let rows: Vec<Vec<(SharedString, Option<Range<usize>>)>> = parsed(source)
        .iter()
        .flat_map(|tree| tree.children().into_iter().flatten())
        .filter(|node| matches!(node, Node::Table(_)))
        .flat_map(|table| table.children().into_iter().flatten())
        .map(|row| {
            let cells = row.children().into_iter().flatten();
            cells
                .map(|cell| (cell.to_string().into(), inner(cell)))
                .collect()
        })
        .collect();
    let ranges = rows.iter().flatten().filter_map(|(_, range)| range.clone());
    let ranges = ranges.collect();
    let shown = state.clone();
    let spots = roots_at(move |area, _, cx| {
        let state = shown.read(cx);
        let rows = rows.into_iter().enumerate().map(|(at, cells)| {
            let cells = cells.into_iter().map(|(words, range)| {
                let (id, role) = match at {
                    0 => ("markdown-column-header", Role::ColumnHeader),
                    _ => ("markdown-cell", Role::Cell),
                };
                let spot = range
                    .and_then(|range| painted(state, &range))
                    .unwrap_or_else(|| Bounds::new(area.origin, size(px(HAIRLINE), px(HAIRLINE))));
                let place = spot.origin - area.origin;
                let cell = div()
                    .absolute()
                    .left(place.x)
                    .top(place.y)
                    .whitespace_nowrap()
                    .text_size(TextSize::Md.size())
                    .font_weight(match at {
                        0 => FontWeight::BOLD,
                        _ => FontWeight::NORMAL,
                    })
                    .child(text(words));
                mark(id, cell).role(role, SharedString::default())
            });
            mark("markdown-row", over().children(cells)).role(Role::Row, SharedString::default())
        });
        let table = mark("markdown-table", over().children(rows))
            .role(Role::Table, SharedString::default());
        vec![(table.into_any_element(), area)]
    });
    following(state, ranges, spots.size_full())
}

fn find_leaves(node: &Node, source: &str, out: &mut Vec<(SharedString, usize)>) {
    let start = match node {
        Node::Paragraph(_) | Node::Heading(_) | Node::TableCell(_) => {
            inner(node).map(|range| range.start)
        }
        // The fence line is not drawn.
        Node::Code(code) => node.position().map(|position| {
            let range = position.start.offset..position.end.offset;
            range.start + source[range].find(&code.value).unwrap_or_default()
        }),
        _ => {
            for child in node.children().into_iter().flatten() {
                find_leaves(child, source, out);
            }
            return;
        }
    };
    let mut words = String::new();
    lines(node, &mut words);
    if let Some(start) = start {
        out.push((words.trim_end().to_owned().into(), start));
    }
}

/// The paragraphs of a block drawn by `state`, each as unseen text where its first line was
/// painted.
pub(crate) fn prose(state: Entity<TextViewState>, source: &str) -> AnyElement {
    let mut found = Vec::new();
    if let Some(tree) = parsed(source) {
        find_leaves(&tree, source, &mut found);
    }
    let ranges = found.iter().map(|&(_, start)| start..start).collect();
    let shown = state.clone();
    let spots = roots_at(move |area, _, cx| {
        let state = shown.read(cx);
        found
            .into_iter()
            .filter_map(|(words, start)| {
                let from = painted(state, &(start..start))?;
                let bounds = Bounds::from_corners(from.origin, area.bottom_right());
                let said = div().text_color(unseen()).child(text(words));
                Some((said.into_any_element(), bounds))
            })
            .collect()
    });
    following(state, ranges, spots.size_full())
}

/// What a note's text view draws without marks of its own.
enum Piece {
    Heading(usize),
    Item(Option<bool>),
    Strong,
    /// The address, when it is one a click opens.
    Link(Option<SharedString>),
}

/// The bullets the text view draws, by list depth.
const BULLETS: [&str; 5] = ["•", "◦", "▪", "‣", "⁃"];

struct Found {
    piece: Piece,
    said: SharedString,
    range: Range<usize>,
    /// The list marker drawn beside the item.
    marker: Option<SharedString>,
}

fn find_pieces(node: &Node, depth: usize, out: &mut Vec<Found>) {
    let piece = match node {
        Node::Heading(heading) => Some(Piece::Heading(heading.depth.into())),
        Node::Strong(_) => Some(Piece::Strong),
        Node::Link(link) => Some(Piece::Link(
            external::is_web_url(&link.url).then(|| link.url.clone().into()),
        )),
        _ => None,
    };
    if let (Some(piece), Some(range)) = (piece, inner(node)) {
        out.push(Found {
            piece,
            said: node.to_string().into(),
            range,
            marker: None,
        });
    }
    if let Node::List(list) = node {
        for (at, child) in list.children.iter().enumerate() {
            let Node::ListItem(item) = child else {
                continue;
            };
            let marker = item.checked.is_none().then(|| match list.ordered {
                true => format!("{}.", list.start.unwrap_or(1) as usize + at).into(),
                false => BULLETS[depth.min(BULLETS.len() - 1)].into(),
            });
            if let Some(position) = child.position() {
                out.push(Found {
                    piece: Piece::Item(item.checked),
                    said: SharedString::default(),
                    range: inner(child).unwrap_or(position.start.offset..position.end.offset),
                    marker,
                });
            }
            find_pieces(child, depth + 1, out);
        }
        return;
    }
    for child in node.children().into_iter().flatten() {
        find_pieces(child, depth, out);
    }
}

/// The headings, list items, bold runs and links of a note drawn by `state`, each as a mark where
/// its text was painted.
pub(crate) fn note(state: Entity<TextViewState>, source: &str) -> AnyElement {
    let mut found = Vec::new();
    if let Some(tree) = parsed(source) {
        find_pieces(&tree, 0, &mut found);
    }
    let ranges = found.iter().map(|found| found.range.clone()).collect();
    let shown = state.clone();
    let spots = roots_at(move |_, _, cx| {
        let state = shown.read(cx);
        found
            .into_iter()
            .filter_map(|found| {
                if let Some(marker) = &found.marker {
                    kira_ui::mark::painted(marker);
                }
                let bounds = painted(state, &found.range)?;
                let spot = div().w(bounds.size.width).h(bounds.size.height);
                let said = div().text_color(unseen()).child(text(found.said));
                let element = match found.piece {
                    Piece::Heading(level) => mark("markdown-heading", spot.child(said))
                        .heading(level)
                        .into_any_element(),
                    Piece::Strong => mark("markdown-strong", spot.child(said))
                        .role(Role::Strong, SharedString::default())
                        .into_any_element(),
                    Piece::Link(url) => {
                        let link = mark("markdown-link", spot.child(said))
                            .role(Role::Link, SharedString::default());
                        match url {
                            Some(url) => link.data("href", url).into_any_element(),
                            None => link.into_any_element(),
                        }
                    }
                    Piece::Item(checked) => {
                        let check = checked.map(|checked| {
                            let dot = div().w(px(HAIRLINE)).h(px(HAIRLINE));
                            mark("markdown-check", dot).readonly_checkbox(checked)
                        });
                        mark("markdown-item", spot.children(check))
                            .role(Role::ListItem, SharedString::default())
                            .into_any_element()
                    }
                };
                Some((element, bounds))
            })
            .collect()
    });
    following(state, ranges, spots.size_full())
}

/// A link or heading of a read document: its role, its text and the source bytes of that text.
pub(crate) type Anchor = (Role, SharedString, Range<usize>);

fn find_anchors(node: &Node, out: &mut Vec<Anchor>) {
    let role = match node {
        Node::Link(_) => Some(Role::Link),
        Node::Heading(_) => Some(Role::Heading),
        _ => None,
    };
    if let (Some(role), Some(range)) = (role, inner(node)) {
        out.push((role, node.to_string().into(), range));
    }
    for child in node.children().into_iter().flatten() {
        find_anchors(child, out);
    }
}

pub(crate) fn anchors(source: &str) -> Vec<Anchor> {
    let mut found = Vec::new();
    if let Some(tree) = parsed(source) {
        find_anchors(&tree, &mut found);
    }
    found
}

/// Unseen boxes where the text view painted `anchors`, so a click on one lands on the real text.
pub(crate) fn placed(state: Entity<TextViewState>, anchors: Vec<Anchor>) -> AnyElement {
    let ranges = anchors.iter().map(|(.., range)| range.clone()).collect();
    let shown = state.clone();
    let spots = roots_at(move |_, _, cx| {
        let state = shown.read(cx);
        anchors
            .into_iter()
            .filter_map(|(role, name, range)| {
                let bounds = painted(state, &range)?;
                let id = match role {
                    Role::Link => "markdown-link",
                    _ => "markdown-heading",
                };
                let spot = div().w(bounds.size.width).h(bounds.size.height);
                let element = mark(id, spot).role(role, name).into_any_element();
                Some((element, bounds))
            })
            .collect()
    });
    following(state, ranges, spots.absolute().size_full())
}

/// A diagram is one picture: these are the shapes and labels of its SVG, in its pixels.
#[derive(Default)]
pub(crate) struct Shapes {
    bars: Vec<Bounds<Pixels>>,
    /// The centre each slice turns about.
    slices: Vec<Point<Pixels>>,
    labels: Vec<Label>,
}

struct Label {
    said: SharedString,
    /// The middle of its line, at the end its anchor names.
    at: Point<Pixels>,
    anchor: Anchored,
    size: f32,
}

#[derive(Clone, Copy)]
enum Anchored {
    Start,
    Middle,
    End,
}

/// The value nearest up the tree, as SVG presentation attributes inherit.
fn attribute<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.ancestors().find_map(|n| n.attribute(name))
}

fn number(node: roxmltree::Node, name: &str) -> f32 {
    let value = node.attribute(name).unwrap_or_default();
    value.trim_end_matches("px").parse().unwrap_or_default()
}

/// The point `x`, `y` of `node` in the picture. The renderer writes every transform as a matrix.
fn placed_at(node: roxmltree::Node, x: f32, y: f32) -> Point<Pixels> {
    let numbers = |value: &str| -> Vec<f32> {
        value
            .split([' ', ','])
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    let (mut x, mut y) = (x, y);
    for up in node.ancestors() {
        let matrix = up
            .attribute("transform")
            .and_then(|t| t.strip_prefix("matrix(")?.strip_suffix(')'))
            .map(numbers);
        if let Some([a, b, c, d, e, f]) = matrix.as_deref() {
            (x, y) = (a * x + c * y + e, b * x + d * y + f);
        }
        if let Some([left, top, _, _]) = up.attribute("viewBox").map(numbers).as_deref() {
            (x, y) = (x - left, y - top);
        }
    }
    point(px(x), px(y))
}

impl Label {
    /// Inter's middle over its baseline, and half its x-height, per point of size.
    const MIDDLE: f32 = 0.364;
    const HALF_X: f32 = 0.273;

    fn read(node: roxmltree::Node) -> Option<Self> {
        let said: String = node
            .descendants()
            .filter(roxmltree::Node::is_text)
            .filter_map(|n| n.text())
            .collect();
        let said = said.trim();
        if said.is_empty() {
            return None;
        }
        let size = attribute(node, "font-size")?.trim_end_matches("px");
        let size: f32 = size.parse().ok()?;
        let raised = match attribute(node, "dominant-baseline") {
            Some("central") => 0.0,
            Some("middle") => Self::MIDDLE - Self::HALF_X,
            _ => Self::MIDDLE,
        };
        let y = number(node, "y") + number(node, "dy") - raised * size;
        Some(Self {
            said: said.to_owned().into(),
            at: placed_at(node, number(node, "x"), y),
            anchor: match attribute(node, "text-anchor") {
                Some("middle") => Anchored::Middle,
                Some("end") => Anchored::End,
                _ => Anchored::Start,
            },
            size,
        })
    }

    fn element(&self) -> AnyElement {
        let height = self.size * BODY_LINE;
        let line = div()
            .absolute()
            .top(self.at.y - px(height / 2.0))
            .w(px(DIAGRAM_LABEL_ROOM))
            .flex()
            .text_size(px(self.size))
            .line_height(px(height));
        let line = match self.anchor {
            Anchored::Start => line.left(self.at.x),
            Anchored::Middle => line
                .left(self.at.x - px(DIAGRAM_LABEL_ROOM / 2.0))
                .justify_center(),
            Anchored::End => line.left(self.at.x - px(DIAGRAM_LABEL_ROOM)).justify_end(),
        };
        let said = div().flex_none().child(text(self.said.clone()));
        line.child(mark("diagram-label", said)).into_any_element()
    }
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
            let group = node
                .parent_element()
                .and_then(|up| up.attribute("id"))
                .unwrap_or_default();
            match node.tag_name().name() {
                "rect" if group.contains("-plot-bar-plot-") => {
                    let origin = placed_at(node, number(node, "x"), number(node, "y"));
                    let (width, height) = (number(node, "width"), number(node, "height"));
                    let bar = Bounds::new(origin, size(px(width), px(height)));
                    shapes.bars.push(bar);
                }
                "path" if group.contains("-slice-") => {
                    shapes.slices.push(placed_at(node, 0.0, 0.0))
                }
                "text" => shapes.labels.extend(Label::read(node)),
                _ => {}
            }
        }
        shapes
    }

    pub(crate) fn element(&self) -> AnyElement {
        let shape = |id: &'static str, at: Point<Pixels>, of: Size<Pixels>| {
            let spot = div().absolute().left(at.x).top(at.y);
            mark(id, spot.w(of.width).h(of.height)).into_any_element()
        };
        let dot = size(px(HAIRLINE), px(HAIRLINE));
        let bars = self.bars.iter();
        let slices = self.slices.iter();
        over()
            .children(bars.map(|bar| shape("diagram-bar", bar.origin, bar.size)))
            .children(slices.map(|&centre| shape("diagram-slice", centre, dot)))
            .children(self.labels.iter().map(Label::element))
            .into_any_element()
    }
}
