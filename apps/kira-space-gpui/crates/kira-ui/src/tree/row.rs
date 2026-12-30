//! The box and name of a row in a side panel's tree, for a host that draws its own rows on
//! `VirtualList`.

use gpui::{
    AnyElement, App, Div, ElementId, HighlightStyle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, relative,
};

use crate::controls::{
    DISABLED_ALPHA, Face, FaceKind, Faced as _, SpinnerIcon, pointer_press, spinner,
};
use crate::icon::icon;
use crate::layout::row;
use crate::mark::{Text, mark, text};
use crate::scale::{BODY_LINE, Space, Width};
use crate::style::KiraStyle as _;
use crate::tokens::{Colour, colours, lengths};

use crate::scale::TREE_CHEVRON as CHEVRON;
use crate::scale::TREE_INDENT as INDENT;
use crate::scale::TREE_INDENT_BASE as INDENT_BASE;
use crate::scale::TREE_TWISTY as TWISTY;

pub struct RowShell {
    pub key: SharedString,
    /// The accessible name.
    pub label: SharedString,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    /// Its children are being read: a spinner takes the chevron's place.
    pub loading: bool,
    pub selected: bool,
    /// The resting and hover fills of a row under a coloured parent.
    pub band: Option<(Colour, Colour)>,
}

/// The indent, role, aria state, fills and twisty of a row. The caller adds its cells and marks it.
/// `twisty_label` names the chevron for what a press does.
pub fn row_shell(
    shell: &RowShell,
    twisty_label: String,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    row_shell_marked(shell, "tree-twisty", twisty_label, on_toggle)
}

/// [`row_shell`] with the twisty under its own test id.
pub fn row_shell_marked(
    shell: &RowShell,
    twisty_testid: &'static str,
    twisty_label: String,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    row_surface(shell).child(twisty(shell, twisty_testid, twisty_label, on_toggle))
}

/// [`row_shell`] without the chevron column, for a list whose leaves align with the rows' own edge.
pub fn row_surface(shell: &RowShell) -> Stateful<Div> {
    let id = ElementId::Name(format!("row:{}", shell.key).into());
    let mut row = filled_box(id, shell.depth, shell.selected, shell.band)
        .role(Role::TreeItem)
        .aria_level(shell.depth + 1)
        .aria_selected(shell.selected)
        .aria_label(shell.label.clone());
    if shell.has_children {
        row = row.aria_expanded(shell.expanded);
    }
    row
}

/// The indent and fills of a side panel's row, for a row that is no tree item: the host sets the
/// role and adds its cells.
pub fn row_box(id: impl Into<ElementId>, depth: usize, selected: bool) -> Stateful<Div> {
    filled_box(id.into(), depth, selected, None)
}

fn filled_box(
    id: ElementId,
    depth: usize,
    selected: bool,
    band: Option<(Colour, Colour)>,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(lengths::S_1))
        .size_full()
        .pl(px(INDENT_BASE + INDENT * depth as f32))
        .pr(px(INDENT_BASE))
        .whitespace_nowrap()
        .overflow_hidden();
    let face = Face::new(FaceKind::Row);
    match band {
        // The edge lies over the row, so selecting it moves nothing.
        Some((_, hover)) if selected => row.face(face.hover(None)).bg(hover.hsla()).child(
            div()
                .absolute()
                .inset_0()
                .framed()
                .border_color(colours::FG.hsla()),
        ),
        Some((rest, hover)) => row.face(face.hover(hover.hsla())).bg(rest.hsla()),
        None => row.face(face.selected(selected)),
    }
}

/// A row of a review's file tree or list: indented by depth, filled where chosen or where the
/// keys are. The caller sets its role and adds its cells.
pub fn pick_row(
    id: impl Into<ElementId>,
    depth: usize,
    selected: bool,
    active: bool,
) -> Stateful<Div> {
    let face = Face::new(FaceKind::Row).selected(selected);
    let mut body = row(Space::S2)
        .id(id.into())
        .face(if active { face.hover(None) } else { face })
        .size_full()
        .pl(Space::S4.px() + Space::S5.px() * depth as f32)
        .pr(Space::S4.px());
    // The web rings the keyboard stop while the list holds focus; over the row, it moves nothing.
    if active {
        let ring = div().absolute().inset_0().framed();
        body = body
            .relative()
            .child(ring.border_color(colours::FOCUS.hsla()));
    }
    if active && !selected {
        body = body.bg(colours::BG_ELEVATED.hsla());
    }
    body
}

/// A tree row with the wider gap and line of a list that shows one line of mixed pieces.
pub fn roomy_row(row: Stateful<Div>) -> Stateful<Div> {
    row.gap(Space::S2.px()).line_height(relative(BODY_LINE))
}

/// The fade of a row while it is dragged.
pub const DRAGGED_ALPHA: f32 = DISABLED_ALPHA;

/// `row` as the container a drop would move the dragged rows into.
pub fn drop_into(row: Stateful<Div>) -> Stateful<Div> {
    row.bg(colours::BG_INPUT.hsla())
        .framed()
        .border_color(colours::FG.hsla())
}

/// The box of the count that follows the pointer in a drag of several rows, in inverse colours.
/// The caller adds its mark and number.
pub fn drag_count() -> Div {
    div()
        .min_w(Width::W5.px())
        .px(Space::S2.px())
        .rounded_full()
        .bg(colours::FG.hsla())
        .text_color(colours::BG_CHROME.hsla())
        .text_center()
}

/// The expand control before a row's name. A press stays off the row under it.
pub fn twisty_button(
    testid: &'static str,
    id: String,
    label: SharedString,
    glyph: AnyElement,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    mark(
        testid,
        div()
            .id(ElementId::Name(id.into()))
            .face(Face::new(FaceKind::Control).hover(None))
            .aria_label(label)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(TWISTY))
            .text_color(colours::FG_MUTED.hsla())
            .map(|el| {
                pointer_press(el, move |_, window, cx| {
                    cx.stop_propagation();
                    on_toggle(window, cx);
                })
            })
            .child(glyph),
    )
    .into_any_element()
}

fn twisty(
    shell: &RowShell,
    testid: &'static str,
    label: String,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    // A leaf keeps the column, so names stay aligned.
    if !shell.has_children {
        return div().flex_none().size(px(TWISTY)).into_any_element();
    }
    let glyph = if shell.loading {
        mark(
            "tree-row-spinner",
            div().child(spinner(CHEVRON, SpinnerIcon::Loading, None)),
        )
        .into_any_element()
    } else {
        let name = if shell.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        };
        icon(name).size(CHEVRON).into_any_element()
    };
    twisty_button(
        testid,
        format!("twisty:{}", shell.key),
        label.into(),
        glyph,
        on_toggle,
    )
}

/// `name` with every occurrence of the lower-cased `query` marked; an empty query marks nothing.
pub fn matched_text(name: &str, query: &str) -> Text {
    let lower = name.to_lowercase();
    let style = HighlightStyle {
        background_color: Some(crate::search_match()),
        ..HighlightStyle::default()
    };
    // Lower-casing may change byte lengths; then nothing is marked rather than the wrong bytes.
    let ranges: Vec<_> = if query.is_empty() || lower.len() != name.len() {
        Vec::new()
    } else {
        lower
            .match_indices(query)
            .map(|(at, hit)| at..at + hit.len())
            .filter(|r| name.is_char_boundary(r.start) && name.is_char_boundary(r.end))
            .map(|r| (r, style))
            .collect()
    };
    text(SharedString::from(name.to_owned())).highlights(ranges)
}
