//! The marks of the last drawn frame, in paint order. One window: a test host shows one.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::collections::HashSet;

use gpui::{
    AnyElement, Bounds, FocusHandle, Hitbox, Hsla, IntoElement, ParentElement as _, Pixels, Role,
    SharedString, Styled as _, TextAlign, Toggled, canvas, div,
};

#[derive(Clone, Debug)]
pub struct Node {
    pub testid: SharedString,
    pub data: Vec<(SharedString, SharedString)>,
    pub role: Option<Role>,
    pub label: Option<String>,
    pub value: Option<String>,
    pub placeholder: Option<String>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    /// Heading level, or depth in a tree.
    pub level: Option<usize>,
    pub checked: Option<Toggled>,
    pub disabled: bool,
    pub focused: bool,
    /// Kept in the tree but hidden from the user, as the web's `display: none` under a mark.
    pub hidden: bool,
    /// The handle the element tracks, so a host can focus it without a click.
    pub focus: Option<FocusHandle>,
    /// Product of the `faded` ancestors' alpha; GPUI applies it at paint, below the colours read.
    pub opacity: f32,
    pub bounds: Bounds<Pixels>,
    /// `bounds` inside the content mask; `None` when nothing is left.
    pub clip: Option<Bounds<Pixels>>,
    pub hitbox: Hitbox,
    /// The inherited text colour, which an icon paints with; `None` on a mark without one.
    pub ink: Option<Hsla>,
    pub scroll: Option<Scroll>,
    pub children: Vec<Child>,
}

impl Node {
    /// A node that states a box and nothing else.
    pub(crate) fn plain(
        testid: &'static str,
        bounds: Bounds<Pixels>,
        clip: Bounds<Pixels>,
        hitbox: Hitbox,
    ) -> Self {
        let clip = clip.intersect(&bounds);
        Self {
            testid: testid.into(),
            data: Vec::new(),
            role: None,
            label: None,
            value: None,
            placeholder: None,
            selected: None,
            expanded: None,
            level: None,
            checked: None,
            disabled: false,
            focused: false,
            hidden: false,
            focus: None,
            opacity: opacity(),
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
            hitbox,
            scroll: None,
            ink: None,
            children: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Scroll {
    pub left: Pixels,
    pub top: Pixels,
    pub width: Pixels,
    pub height: Pixels,
}

#[derive(Clone, Debug)]
pub struct TextNode {
    pub text: String,
    pub bounds: Bounds<Pixels>,
    pub clip: Option<Bounds<Pixels>>,
    /// What is painted stops short of `text`.
    pub truncated: bool,
    /// Byte ranges of `text`, each with its colour and the weight a highlight gives it.
    pub runs: Vec<(std::ops::Range<usize>, Hsla, Option<f32>)>,
    /// Repeats part of a sibling's text, so that a mark over a range reads it; only that mark does.
    pub echo: bool,
    /// What is drawn where `text` is not: capitals.
    pub shown: Option<String>,
    /// What a text field shows. A spec reads it as the field's value, never as content.
    pub field: bool,
    pub font: Option<Font>,
    /// Left edge and width of the glyphs, which may be narrower than `bounds`; `None` for a text
    /// of several lines.
    pub ink: Option<(Pixels, Pixels)>,
    pub align: TextAlign,
}

/// What a text is set in, before any highlight changes a part of it.
#[derive(Clone, Debug)]
pub struct Font {
    pub size: Pixels,
    pub weight: f32,
    pub family: SharedString,
}

#[derive(Clone, Debug)]
pub enum Child {
    Node(Box<Node>),
    Text(TextNode),
}

#[derive(Default)]
struct Store {
    roots: Vec<Child>,
    open: Vec<Node>,
    /// Every string a mark or a widget has shown since `reset`, one entry per line.
    known: HashSet<String>,
    /// Alpha of each open `faded` element.
    fades: Vec<f32>,
    /// Where an element is laid out but drawn clear.
    clear: Vec<Bounds<Pixels>>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with_borrow_mut(f)
}

/// Forgets everything, for a new window.
pub fn reset() {
    with(|store| *store = Store::default());
}

/// The top-level children of the last drawn frame.
pub fn tree() -> Vec<Child> {
    with(|store| store.roots.clone())
}

/// The areas of the last drawn frame where nothing that lies inside is drawn.
pub fn clear_areas() -> Vec<Bounds<Pixels>> {
    with(|store| store.clear.clone())
}

pub(crate) fn clear(bounds: Bounds<Pixels>) {
    with(|store| store.clear.push(bounds));
}

/// Whether some mark has shown `line`.
pub fn knows(line: &str) -> bool {
    with(|store| store.known.contains(line))
}

/// Whether some shown line starts with `prefix`.
pub fn begins(prefix: &str) -> bool {
    with(|store| store.known.iter().any(|line| line.starts_with(prefix)))
}

/// Whether some shown line holds `c`.
pub fn shows(c: char) -> bool {
    with(|store| store.known.iter().any(|line| line.contains(c)))
}

/// Those of `shaped` that are visual rows of a soft-wrapped shown line, or the pieces measured
/// while looking for the breaks: each starts where a row starts.
pub fn wrapped_rows<'a>(shaped: &[&'a str]) -> HashSet<&'a str> {
    with(|store| {
        let mut rows = HashSet::new();
        for line in &store.known {
            tile(line, shaped, &mut rows);
        }
        rows
    })
}

/// Adds those of `shaped` that lie in a tiling of `line` from its start. A row ends in white
/// space or punctuation or before punctuation, where the wrapper breaks, or ends the line. In a
/// line too long for one row it may end anywhere: a word longer than a row breaks inside, and
/// the wrapper measures prefixes of any length to find where.
fn tile<'a>(line: &str, shaped: &[&'a str], rows: &mut HashSet<&'a str>) {
    const LONG: usize = 80;
    let mut starts = BTreeSet::from([0]);
    while let Some(start) = starts.pop_first() {
        for &row in shaped {
            let end = start + row.len();
            if row.is_empty() || !line[start..].starts_with(row) {
                continue;
            }
            let punctuation = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
            if line.len() >= LONG
                || row.ends_with(|c: char| c.is_whitespace() || punctuation(c))
                || line[end..].chars().next().is_none_or(punctuation)
            {
                rows.insert(row);
                if end < line.len() {
                    starts.insert(end);
                }
            }
        }
    }
}

/// Counts `text` as shown to specs.
pub(crate) fn note(text: &str) {
    with(|store| {
        for line in text.split('\n') {
            if !store.known.contains(line) {
                store.known.insert(line.to_owned());
            }
        }
    });
}

/// The alpha every open `faded` ancestor leaves on what is painted now.
pub(crate) fn opacity() -> f32 {
    with(|store| store.fades.iter().product())
}

pub(crate) fn fade(alpha: f32) {
    with(|store| store.fades.push(alpha));
}

pub(crate) fn unfade() {
    with(|store| store.fades.pop());
}

pub(crate) fn begin(node: Node) {
    with(|store| store.open.push(node));
}

/// Hides the open mark and, once it closes, everything in it.
pub(crate) fn hide() {
    with(|store| {
        if let Some(node) = store.open.last_mut() {
            node.hidden = true;
        }
    });
}

fn hide_all(children: &mut [Child]) {
    for child in children {
        if let Child::Node(node) = child {
            node.hidden = true;
            hide_all(&mut node.children);
        }
    }
}

pub(crate) fn end() {
    with(|store| {
        if let Some(mut node) = store.open.pop() {
            if node.hidden {
                hide_all(&mut node.children);
            }
            push(store, Child::Node(Box::new(node)));
        }
    });
}

pub(crate) fn text(node: TextNode) {
    with(|store| push(store, Child::Text(node)));
}

fn push(store: &mut Store, child: Child) {
    match store.open.last_mut() {
        Some(parent) => parent.children.push(child),
        None => store.roots.push(child),
    }
}

/// The outermost element of a window: its paint starts the frame's record.
pub fn frame(child: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .child(
            canvas(
                |_, _, _| {},
                |_, (), _, _| {
                    with(|store| {
                        store.roots.clear();
                        store.open.clear();
                        store.fades.clear();
                        store.clear.clear();
                    });
                },
            )
            .absolute()
            .size_0(),
        )
        .child(child)
        .into_any_element()
}

/// The first marked node with `id`, depth first.
#[cfg(test)]
pub(crate) fn find<'a>(children: &'a [Child], id: &str) -> Option<&'a Node> {
    children.iter().find_map(|child| match child {
        Child::Node(node) if node.testid == id => Some(&**node),
        Child::Node(node) => find(&node.children, id),
        Child::Text(_) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, div, point, px, size};

    use super::{Child, find, reset, tree};
    use crate::style::faded;
    use crate::{mark, text};

    /// Fades multiply: the node reports its ancestors', the text colour also the element's own.
    #[gpui::test]
    fn fade_reaches_recorded_colour(cx: &mut TestAppContext) {
        cx.update(|app| app.set_reduce_motion(true));
        let cx = cx.add_empty_window();
        reset();
        cx.draw(point(px(0.), px(0.)), size(px(200.), px(100.)), |_, _| {
            super::frame(faded(
                div().child(mark("inner", faded(div().child(text("hi")), 0.5))),
                0.5,
            ))
        });
        let roots = tree();
        let node = find(&roots, "inner").expect("inner is marked");
        assert!((node.opacity - 0.5).abs() < 1e-6);
        let Some(Child::Text(shown)) = node.children.first() else {
            panic!("the text is recorded under its mark");
        };
        assert!((shown.runs[0].1.a - 0.25).abs() < 1e-6);
    }

    #[test]
    fn only_a_tiling_from_the_start_is_wrapped_rows() {
        let mut rows = HashSet::new();
        let shaped = ["select ", "* from ", "orders", "from ", "Save"];
        tile("select * from orders", &shaped, &mut rows);
        assert_eq!(rows, HashSet::from(["select ", "* from ", "orders"]));
        rows.clear();
        tile("Click Save", &shaped, &mut rows);
        assert!(rows.is_empty());
    }
}
