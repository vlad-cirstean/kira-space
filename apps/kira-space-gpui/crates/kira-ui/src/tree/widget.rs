//! A tree of rows over `VirtualList`: chevrons, indent by depth. Expansion and selection are the
//! host's when it listens for their change, the widget's otherwise.

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

use super::row::twisty_button;
use super::rows::{TreeNode, TreeRow, flatten, reveal};
use crate::controls::{Face, FaceKind, Faced as _};
use crate::icon::{file_icon, icon};
use crate::list::{ListHandle, ListRow, virtual_list};
use crate::mark::{mark, text};
use crate::style::{Density, KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

type OnKey = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnToggle = Rc<dyn Fn(&str, bool, &mut Window, &mut App)>;
type OnMenu = Rc<dyn Fn(&str, Point<Pixels>, &mut Window, &mut App)>;
type OnVisible = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;

/// The flattened rows, kept until the nodes or the open groups change.
struct Flat {
    nodes: Rc<Vec<TreeNode>>,
    open: HashSet<SharedString>,
    rows: Rc<Vec<TreeRow>>,
    list: Rc<Vec<ListRow>>,
}

/// Keeps `key` as the selection of a tree that keeps its own.
fn pick(picked: &Entity<Option<SharedString>>, key: &SharedString, cx: &mut App) {
    picked.update(cx, |picked, cx| {
        *picked = Some(key.clone());
        cx.notify();
    });
}

#[derive(IntoElement)]
pub struct Tree {
    testid: SharedString,
    nodes: Rc<Vec<TreeNode>>,
    expanded: Vec<SharedString>,
    selected: Option<SharedString>,
    density: Density,
    on_select: Option<OnKey>,
    on_open: Option<OnKey>,
    on_move: Option<OnKey>,
    on_toggle: Option<OnToggle>,
    handle: Option<ListHandle>,
    focus_rows: bool,
    on_menu: Option<OnMenu>,
    on_visible: Option<OnVisible>,
}

/// A tree with the groups in `expanded` open. Its test id is the list's; rows are `<id>-row`.
///
/// Pass nodes as a shared `Rc` that changes only when they do: the rows are kept per `Rc`.
pub fn tree(testid: impl Into<SharedString>, nodes: impl Into<Rc<Vec<TreeNode>>>) -> Tree {
    Tree {
        testid: testid.into(),
        nodes: nodes.into(),
        expanded: Vec::new(),
        selected: None,
        density: Density::current(),
        on_select: None,
        on_open: None,
        on_move: None,
        on_toggle: None,
        handle: None,
        focus_rows: false,
        on_menu: None,
        on_visible: None,
    }
}

impl Tree {
    /// The open groups: where the widget starts, or what it shows when `on_toggle` is set.
    #[must_use]
    pub fn expanded(mut self, keys: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.expanded = keys.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn selected(mut self, key: Option<impl Into<SharedString>>) -> Self {
        self.selected = key.map(Into::into);
        self
    }

    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    on_select_method!();

    #[must_use]
    pub fn on_open(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    /// Arrow, Home and End keys moved the selection; without this `on_select` runs for them.
    #[must_use]
    pub fn on_move(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    /// The reader opened or closed a group, by the keys or a click on the chevron. With it the
    /// host owns the open groups and passes them in `expanded`.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(&str, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// The host's hold on the active row. A request for a row in a closed group opens its
    /// ancestors when the widget owns the open groups; a host that owns them opens them itself
    /// (`reveal`).
    #[must_use]
    pub fn handle(mut self, handle: &ListHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// Each row holds the focus itself, the roving stop alone in the tab order.
    #[must_use]
    pub fn focus_rows(mut self) -> Self {
        self.focus_rows = true;
        self
    }

    /// A right click, the context menu key or Shift+F10 on a row.
    #[must_use]
    pub fn on_menu(
        mut self,
        f: impl Fn(&str, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(f));
        self
    }

    /// The keys of the rows drawn changed.
    #[must_use]
    pub fn on_visible(
        mut self,
        f: impl Fn(&[SharedString], &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_visible = Some(Rc::new(f));
        self
    }
}

fn row_element(
    testid: &SharedString,
    row: &TreeRow,
    selected: bool,
    active: bool,
    focus: Option<FocusHandle>,
    toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let chevron = if row.has_children {
        let name = if row.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let want = !row.expanded;
        let twisty = twisty_button(
            "tree-node-twisty",
            format!("twisty-{}", row.key),
            row.label.clone(),
            icon(name).ink(colours::FG.hsla()).into_any_element(),
            move |window, cx| toggle(want, window, cx),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(lengths::ICON_BOX))
            .child(twisty)
    } else {
        div().flex_none().size(px(lengths::ICON_BOX))
    };
    let mut body = div()
        .id(ElementId::Name(format!("node-{}", row.key).into()))
        .role(Role::TreeItem)
        .aria_level(row.depth + 1)
        .aria_selected(selected)
        .size_full()
        .flex()
        .items_center()
        .gap(px(lengths::S_2))
        .pl(px(lengths::S_3 + lengths::ICON_BOX * row.depth as f32))
        .text_scale(TextSize::Md)
        .text_color(colours::FG.hsla())
        .child(chevron)
        .face(Face::new(FaceKind::Row).selected(selected));
    if row.has_children {
        body = body.aria_expanded(row.expanded);
    }
    if let Some(focus) = &focus {
        body = body.track_focus(focus);
    }
    let extra = row.extra.as_deref();
    if let Some(path) = extra.and_then(|e| e.file_icon.clone()) {
        body = body.child(mark("tree-node-icon", file_icon(path)));
    } else if let Some(name) = &row.icon {
        body = body.child(mark("tree-node-icon", icon(name.clone())));
    }
    let mut label = div()
        .truncated(Truncate::End)
        .child(text(row.label.clone()));
    if let Some(colour) = extra.and_then(|e| e.colour) {
        label = label.text_color(colour.hsla());
    }
    if extra.is_some_and(|e| e.struck) {
        label = label.line_through();
    }
    let mut marked = mark(
        format!("{testid}-row"),
        body.child(mark("tree-label", label)),
    )
    .data("key", row.key.clone())
    .depth(row.depth)
    .selected(selected)
    .focused(active)
    .flag("disabled", row.disabled);
    for (name, value) in extra.into_iter().flat_map(|e| &e.data) {
        marked = marked.data(name, value.clone());
    }
    if let Some(focus) = &focus {
        marked = marked.focus(focus);
    }
    marked
}

impl RenderOnce for Tree {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial: HashSet<SharedString> = self.expanded.iter().cloned().collect();
        let own_open = self.on_toggle.is_none();
        let open = window.use_keyed_state(
            ElementId::Name(format!("{}-expanded", self.testid).into()),
            cx,
            {
                let initial = initial.clone();
                move |_, _| initial
            },
        );
        if !own_open && *open.read(cx) != initial {
            open.update(cx, |set, _| *set = initial);
        }
        if own_open && let Some(wanted) = self.handle.as_ref().and_then(ListHandle::wanted) {
            let above = reveal(&self.nodes, &wanted);
            open.update(cx, |set, _| set.extend(above));
        }
        // Without `on_select` the tree keeps its own selection, starting at `selected`.
        let picked = window.use_keyed_state(
            ElementId::Name(format!("{}-selected", self.testid).into()),
            cx,
            {
                let initial = self.selected.clone();
                move |_, _| initial
            },
        );
        let own_selection = self.on_select.is_none();
        let picked_for_move = picked.clone();
        let kept = window.use_keyed_state(
            ElementId::Name(format!("{}-rows", self.testid).into()),
            cx,
            |_, _| None::<Flat>,
        );
        let fresh = kept.read(cx).as_ref().is_none_or(|flat| {
            !Rc::ptr_eq(&flat.nodes, &self.nodes) || flat.open != *open.read(cx)
        });
        if fresh {
            let set = open.read(cx).clone();
            let rows = flatten(&self.nodes, &set);
            let list = rows
                .iter()
                .map(|r| ListRow {
                    key: r.key.clone(),
                    testid: format!("{}-row", self.testid).into(),
                    label: Some(r.label.clone()),
                    disabled: r.disabled,
                    depth: r.depth,
                    has_children: r.has_children,
                    expanded: r.expanded,
                })
                .collect();
            let flat = Flat {
                nodes: self.nodes.clone(),
                open: set,
                rows: Rc::new(rows),
                list: Rc::new(list),
            };
            kept.update(cx, |kept, _| *kept = Some(flat));
        }
        let (rows, list_rows) = kept
            .read(cx)
            .as_ref()
            .map(|flat| (flat.rows.clone(), flat.list.clone()))
            .unwrap_or_default();

        let set_open = {
            let open = open.clone();
            let notify = self.on_toggle.clone();
            move |key: &str, expand: bool, window: &mut Window, cx: &mut App| match &notify {
                Some(f) => f(key, expand, window, cx),
                None => open.update(cx, |set, cx| {
                    if expand {
                        set.insert(SharedString::from(key.to_owned()));
                    } else {
                        set.remove(key);
                    }
                    cx.notify();
                }),
            }
        };
        let set_open = Rc::new(set_open);
        let selected = if own_selection {
            picked.read(cx).clone()
        } else {
            self.selected.clone()
        };
        let stops = self.focus_rows.then(|| {
            let key = ElementId::Name(format!("{}-stops", self.testid).into());
            let own = window.use_keyed_state(key, cx, |_, _| ListHandle::default());
            self.handle.clone().unwrap_or_else(|| own.read(cx).clone())
        });
        let row_stops = stops.clone();
        let testid = self.testid.clone();
        let render_rows = rows.clone();
        let toggler = set_open.clone();
        let mut list = virtual_list(
            self.testid.clone(),
            list_rows,
            self.density.row_height(),
            move |ctx, _, cx| {
                let row = &render_rows[ctx.index];
                let focus = row_stops
                    .as_ref()
                    .map(|stops| stops.row_focus(&row.key, ctx.active, cx));
                let key = row.key.clone();
                let toggler = toggler.clone();
                row_element(
                    &testid,
                    row,
                    selected.as_ref() == Some(&row.key),
                    ctx.active && ctx.focused,
                    focus,
                    move |expand, window, cx| toggler(&key, expand, window, cx),
                )
                .into_any_element()
            },
        )
        .tree(true)
        .on_toggle({
            let rows = rows.clone();
            let set_open = set_open.clone();
            move |index, expand, window, cx| set_open(&rows[index].key, expand, window, cx)
        });
        {
            let rows = rows.clone();
            let on_select = self.on_select;
            list = list.on_select(move |index, window, cx| {
                if own_selection {
                    pick(&picked, &rows[index].key, cx);
                }
                if let Some(f) = &on_select {
                    f(&rows[index].key, window, cx);
                }
            });
        }
        if let Some(f) = self.on_move {
            let rows = rows.clone();
            let picked = picked_for_move;
            list = list.on_move(move |index, window, cx| {
                if own_selection {
                    pick(&picked, &rows[index].key, cx);
                }
                f(&rows[index].key, window, cx);
            });
        }
        if let Some(f) = self.on_open {
            let rows = rows.clone();
            list = list.on_open(move |index, window, cx| f(&rows[index].key, window, cx));
        }
        if let Some(handle) = stops.as_ref().or(self.handle.as_ref()) {
            list = list.handle(handle);
        }
        if let Some(f) = self.on_menu {
            let rows = rows.clone();
            list = list.on_menu(move |index, at, window, cx| f(&rows[index].key, at, window, cx));
        }
        if let Some(f) = self.on_visible {
            let rows = rows.clone();
            list = list.on_visible(move |range: Range<usize>, window, cx| {
                let keys: Vec<SharedString> = rows
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .map(|r| r.key.clone())
                    .collect();
                f(&keys, window, cx);
            });
        }
        list
    }
}
