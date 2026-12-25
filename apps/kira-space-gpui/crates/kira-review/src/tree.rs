//! The rows of a file tree: what each shows and what a pointer or key on it asks for. The owner
//! keeps the rows, the selection and the expanded set, so a source that loads folder by folder fits
//! as well as a whole list.

use kira_ui::controls::{DATA_FONT, status_dot};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::Height;
use kira_ui::scale::Space;
use std::rc::Rc;

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, relative,
};

use kira_ui::forms::form_checkbox;
use kira_ui::icon::{file_icon, icon};
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours};

use crate::model::Attention;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Added,
    Changed,
    Removed,
}

impl Tone {
    pub fn name(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }

    pub fn token(self) -> Colour {
        match self {
            Self::Added => colours::OK,
            Self::Changed => colours::WARN,
            Self::Removed => colours::ERROR,
        }
    }
}

/// The letter at the end of a file row and what its tooltip says.
#[derive(Clone, Debug)]
pub struct Status {
    pub letter: &'static str,
    pub tone: Tone,
    pub tip: SharedString,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Dir {
        expanded: bool,
        /// The muted count at the end of the row.
        files: Option<SharedString>,
    },
    File {
        /// A rename reads `from -> name`.
        from: Option<SharedString>,
        /// The folder a flat row names after the file.
        dir: Option<SharedString>,
        status: Option<Status>,
    },
}

#[derive(Clone, Debug)]
pub struct Item {
    /// The full path, and the row's identity.
    pub path: SharedString,
    pub name: SharedString,
    pub depth: usize,
    pub kind: Kind,
    /// A reviewed box before the row.
    pub check: Option<Check>,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub state: Attention,
    /// What the box does when pressed.
    pub label: SharedString,
}

#[derive(Clone, Copy, Debug)]
pub enum TreeEvent {
    /// A click, Space or an arrow key put the selection on a row; a file row previews.
    Select(usize),
    /// Open or close a folder.
    Toggle(usize, bool),
    /// Enter or a double click on a file row.
    Open(usize),
    /// A right click or the menu key.
    Menu(usize, Point<Pixels>),
    /// The row's reviewed box.
    Check(usize),
}

type OnEvent = Rc<dyn Fn(TreeEvent, &mut Window, &mut App)>;
/// The row at an index.
pub type ItemAt = Rc<dyn Fn(usize, &App) -> Item>;

pub struct FileRows {
    /// Also the prefix of the row marks: `<testid>-row`.
    pub testid: SharedString,
    /// What the list is named for a screen reader.
    pub label: SharedString,
    pub tree: bool,
    /// One per row, keyed by path, with depth and folder state for the arrow keys.
    pub rows: Rc<Vec<ListRow>>,
    /// The row at an index, read only for the rows in view.
    pub item: ItemAt,
    pub selected: Option<usize>,
    pub handle: ListHandle,
}

pub fn file_rows(spec: FileRows, on_event: OnEvent) -> impl IntoElement {
    let FileRows {
        testid,
        label,
        tree,
        rows,
        item,
        selected,
        handle,
    } = spec;
    let prefix = testid.clone();
    let folders = rows.clone();
    let draw = item.clone();
    let checked = on_event.clone();
    let (keys, stops) = (rows.clone(), handle.clone());
    let list = virtual_list(
        format!("{testid}-list"),
        rows,
        Height::Row.px(),
        move |at, _, cx| {
            let data_font = SharedString::from(DATA_FONT);
            // Each row holds the focus itself, the stop alone in the tab order.
            let focus = keys
                .get(at.index)
                .map(|row| (stops.row_focus(&row.key, at.active, cx), at.active));
            let shown = Shown {
                selected: selected == Some(at.index),
                active: at.active && at.focused,
            };
            let press = {
                let (checked, at) = (checked.clone(), at.index);
                move |window: &mut Window, cx: &mut App| checked(TreeEvent::Check(at), window, cx)
            };
            row(
                &prefix,
                draw(at.index, cx),
                tree,
                shown,
                focus,
                data_font,
                press,
            )
        },
    )
    .handle(&handle)
    .tree(tree);
    let select = {
        let (on_event, folders) = (on_event.clone(), folders.clone());
        move |at: usize, window: &mut Window, cx: &mut App| {
            on_event(TreeEvent::Select(at), window, cx);
            if let Some(row) = folders.get(at).filter(|row| row.has_children) {
                on_event(TreeEvent::Toggle(at, !row.expanded), window, cx);
            }
        }
    };
    let moved = on_event.clone();
    let open = {
        let (on_event, folders) = (on_event.clone(), folders.clone());
        move |at: usize, window: &mut Window, cx: &mut App| match folders
            .get(at)
            .filter(|row| row.has_children)
        {
            // A double click already toggled twice; only Enter still has to.
            Some(row) => {
                if window.last_input_was_keyboard() {
                    on_event(TreeEvent::Toggle(at, !row.expanded), window, cx);
                }
            }
            _ => on_event(TreeEvent::Open(at), window, cx),
        }
    };
    let toggled = on_event.clone();
    let list = list
        .on_select(select)
        .on_move(move |at, window, cx| moved(TreeEvent::Select(at), window, cx))
        .on_open(open)
        .on_menu(move |at, point, window, cx| on_event(TreeEvent::Menu(at, point), window, cx));
    let list = if tree {
        list.on_toggle(move |at, open, window, cx| toggled(TreeEvent::Toggle(at, open), window, cx))
    } else {
        list
    };
    div()
        .id(testid)
        .role(if tree { Role::Tree } else { Role::Group })
        .aria_label(label)
        .flex_1()
        .min_h_0()
        .child(list)
}

/// How a row stands out: chosen, or where the keyboard is.
#[derive(Clone, Copy)]
struct Shown {
    selected: bool,
    active: bool,
}

fn row(
    testid: &SharedString,
    item: Item,
    tree: bool,
    shown: Shown,
    focus: Option<(FocusHandle, bool)>,
    data_font: SharedString,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let Shown { selected, active } = shown;
    let role = if tree {
        Role::TreeItem
    } else {
        Role::ListBoxOption
    };
    let Item {
        path,
        name,
        depth,
        kind,
        check,
    } = item;
    let state = check
        .as_ref()
        .filter(|_| matches!(kind, Kind::File { .. }))
        .map(|c| c.state);
    let reviewed = state.map(Attention::name);
    let check = check.map(|check| {
        let id = match kind {
            Kind::Dir { .. } => SharedString::from("review-folder-check"),
            Kind::File { .. } => format!("{testid}-check-{path}").into(),
        };
        let boxed = form_checkbox(id, check.label)
            .bare()
            .checked(check.state == Attention::Reviewed)
            .indeterminate(check.state == Attention::Partial)
            .on_change(move |_, window, cx| press(window, cx));
        div()
            .id("check")
            .flex_none()
            // The box's press is not the row's.
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(boxed)
    });
    let expanded = match &kind {
        Kind::Dir { expanded, .. } => Some(*expanded),
        Kind::File { .. } => None,
    };
    let body = kira_ui::row(Space::S2)
        .id(path.clone())
        .role(role)
        .aria_selected(selected)
        .when_some(expanded, |el, open| el.aria_expanded(open))
        .when(tree, |el| el.aria_level(depth + 1))
        .size_full()
        .pl(Space::S4.px() + Space::S5.px() * depth as f32)
        .pr(Space::S4.px())
        .cursor_pointer();
    let body = if selected {
        body.bg(colours::SELECT.hsla())
    } else if active {
        body.bg(colours::BG_ELEVATED.hsla())
    } else {
        body.hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
    };
    let muted = colours::FG_MUTED.hsla();
    let body = body.children(check);
    let body = match kind {
        Kind::Dir { expanded, files } => body
            .child(mark(
                "tree-twisty",
                div().child(icon(if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                })),
            ))
            .child(icon(if expanded { "folder-opened" } else { "folder" }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(name.clone())),
            )
            .when_some(files, |el, files| {
                el.child(
                    div()
                        .flex_none()
                        .text_scale(TextSize::Sm)
                        .text_color(muted)
                        .child(text(files)),
                )
            }),
        Kind::File { from, dir, status } => {
            let named = kira_ui::row(Space::S2)
                .flex_1()
                .min_w_0()
                .when_some(from, |el, from| {
                    el.child(div().truncate().text_color(muted).child(text(from)))
                        .child(icon("arrow-small-right"))
                })
                .child(
                    div()
                        .truncate()
                        .when(state == Some(Attention::Changed), |el| {
                            el.text_color(colours::WARN.hsla())
                        })
                        .when(state == Some(Attention::Reviewed), |el| {
                            el.text_color(muted)
                        })
                        .child(text(name.clone())),
                )
                .when_some(dir, |el, dir| {
                    el.child(
                        div()
                            .truncate()
                            .text_scale(TextSize::Sm)
                            .text_color(muted)
                            .child(text(dir)),
                    )
                });
            body.child(file_icon(path.clone()))
                .child(named)
                .when_some(status, |el, status| {
                    let letter = div()
                        .id("status")
                        .flex_none()
                        .font_family(data_font)
                        .text_scale(TextSize::Sm)
                        .line_height(relative(1.0))
                        .text_color(status.tone.token().hsla())
                        .delayed_tooltip(tooltip(status.tip.clone(), None))
                        .child(text(status.letter));
                    el.child(
                        mark(format!("{testid}-status"), letter)
                            .font_data()
                            .data("tone", status.tone.name())
                            .data("kira-tip", status.tip),
                    )
                })
                .children(
                    (state == Some(Attention::Changed))
                        .then(|| status_dot(kira_ui::controls::Tone::Warn, false, None)),
                )
        }
    };
    let (body, focus) = match focus {
        Some((handle, stop)) => (body.track_focus(&handle), Some((handle, stop))),
        None => (body, None),
    };
    let marked = mark(format!("{testid}-row"), body)
        .data("path", path)
        .depth(depth)
        .flag("selected", selected)
        .role(role, name);
    let marked = match reviewed {
        Some(state) => marked.data("review-state", state),
        None => marked,
    };
    match focus {
        Some((handle, stop)) => marked
            .focus(&handle)
            .data("tabindex", if stop { "0" } else { "-1" })
            .into_any_element(),
        None => marked.into_any_element(),
    }
}
