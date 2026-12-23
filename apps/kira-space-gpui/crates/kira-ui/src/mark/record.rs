//! The marks of the last drawn frame, in paint order. One window: a test host shows one.

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::{
    AnyElement, Bounds, Hitbox, Hsla, IntoElement, ParentElement as _, Pixels, Role, SharedString,
    Styled as _, Toggled, canvas, div,
};

#[derive(Clone, Debug)]
pub struct Node {
    pub testid: SharedString,
    pub data: Vec<(SharedString, SharedString)>,
    pub role: Option<Role>,
    pub label: Option<String>,
    pub value: Option<String>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    /// Heading level, or depth in a tree.
    pub level: Option<usize>,
    pub checked: Option<Toggled>,
    pub disabled: bool,
    pub focused: bool,
    pub bounds: Bounds<Pixels>,
    /// `bounds` inside the content mask; `None` when nothing is left.
    pub clip: Option<Bounds<Pixels>>,
    pub hitbox: Hitbox,
    pub scroll: Option<Scroll>,
    pub children: Vec<Child>,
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
    /// Byte ranges of `text`, each with its colour.
    pub runs: Vec<(std::ops::Range<usize>, Hsla)>,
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

/// Whether some mark has shown `line`.
pub fn knows(line: &str) -> bool {
    with(|store| store.known.contains(line))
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

pub(crate) fn begin(node: Node) {
    with(|store| store.open.push(node));
}

pub(crate) fn end() {
    with(|store| {
        if let Some(node) = store.open.pop() {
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
                    });
                },
            )
            .absolute()
            .size_0(),
        )
        .child(child)
        .into_any_element()
}
