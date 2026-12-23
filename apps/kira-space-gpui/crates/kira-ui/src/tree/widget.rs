//! A tree of rows over `VirtualList`: chevrons, indent by depth, expansion kept in the widget.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::rows::{TreeNode, TreeRow, flatten};
use crate::icon::icon;
use crate::list::{ListRow, virtual_list};
use crate::mark::{mark, text};
use crate::style::{Density, KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

type OnKey = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnToggle = Rc<dyn Fn(&str, bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Tree {
    testid: SharedString,
    nodes: Rc<Vec<TreeNode>>,
    expanded: Vec<SharedString>,
    selected: Option<SharedString>,
    density: Density,
    on_select: Option<OnKey>,
    on_open: Option<OnKey>,
    on_toggle: Option<OnToggle>,
}

/// A tree whose groups in `expanded` start open. Its test id is the list's; rows are `<id>-row`.
pub fn tree(testid: impl Into<SharedString>, nodes: Vec<TreeNode>) -> Tree {
    Tree {
        testid: testid.into(),
        nodes: Rc::new(nodes),
        expanded: Vec::new(),
        selected: None,
        density: Density::default(),
        on_select: None,
        on_open: None,
        on_toggle: None,
    }
}

impl Tree {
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

    #[must_use]
    pub fn on_select(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_open(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    /// A group opened or closed, by key and by the keys or a click on the chevron.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(&str, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

fn row_element(
    testid: &SharedString,
    row: &TreeRow,
    selected: bool,
    active: bool,
    toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let chevron = if row.has_children {
        let name = if row.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let want = !row.expanded;
        div()
            .id(ElementId::Name(format!("twisty-{}", row.key).into()))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                toggle(want, window, cx);
            })
            .child(icon(name))
    } else {
        div()
            .id(ElementId::Name(format!("twisty-{}", row.key).into()))
            .size(px(lengths::ICON_BOX))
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
        .child(chevron);
    if row.has_children {
        body = body.aria_expanded(row.expanded);
    }
    if selected {
        body = body
            .bg(colours::SELECT.hsla())
            .text_color(colours::SELECT_TEXT.hsla());
    }
    if let Some(name) = &row.icon {
        body = body.child(mark("tree-node-icon", icon(name.clone())));
    }
    let label = mark(
        "tree-label",
        div()
            .truncated(Truncate::End)
            .child(text(row.label.clone())),
    );
    mark(format!("{testid}-row"), body.child(label))
        .data("key", row.key.clone())
        .depth(row.depth)
        .selected(selected)
        .focused(active)
        .flag("disabled", row.disabled)
}

impl RenderOnce for Tree {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial: HashSet<SharedString> = self.expanded.iter().cloned().collect();
        let open = window.use_keyed_state(
            ElementId::Name(format!("{}-expanded", self.testid).into()),
            cx,
            move |_, _| initial,
        );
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
        let rows: Rc<Vec<TreeRow>> = Rc::new(flatten(&self.nodes, open.read(cx)));
        let list_rows: Vec<ListRow> = rows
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

        let set_open = {
            let open = open.clone();
            let notify = self.on_toggle.clone();
            move |key: &str, expand: bool, window: &mut Window, cx: &mut App| {
                open.update(cx, |set, cx| {
                    if expand {
                        set.insert(SharedString::from(key.to_owned()));
                    } else {
                        set.remove(key);
                    }
                    cx.notify();
                });
                if let Some(f) = &notify {
                    f(key, expand, window, cx);
                }
            }
        };
        let set_open = Rc::new(set_open);
        let selected = if own_selection {
            picked.read(cx).clone()
        } else {
            self.selected.clone()
        };
        let testid = self.testid.clone();
        let render_rows = rows.clone();
        let toggler = set_open.clone();
        let mut list = virtual_list(
            self.testid.clone(),
            list_rows,
            self.density.row_height(),
            move |ctx, _, _| {
                let row = &render_rows[ctx.index];
                let key = row.key.clone();
                let toggler = toggler.clone();
                row_element(
                    &testid,
                    row,
                    selected.as_ref() == Some(&row.key),
                    ctx.active && ctx.focused,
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
                    picked.update(cx, |picked, cx| {
                        *picked = Some(rows[index].key.clone());
                        cx.notify();
                    });
                }
                if let Some(f) = &on_select {
                    f(&rows[index].key, window, cx);
                }
            });
        }
        if let Some(f) = self.on_open {
            let rows = rows.clone();
            list = list.on_open(move |index, window, cx| f(&rows[index].key, window, cx));
        }
        list
    }
}
