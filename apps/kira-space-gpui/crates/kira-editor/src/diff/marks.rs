//! What a host draws over the modified side of a diff: cards under lines and marks on line numbers.

use kira_ui::Space;
use kira_ui::controls::{Face, FaceKind, Press, focus_for, press};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::DIFF_RULER_LANE_W;
use kira_ui::style::KiraStyle as _;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, ClickEvent, ElementId, Entity, InteractiveElement as _, IntoElement as _,
    MouseButton, ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _,
    Styled as _, div, px,
};
use gpui_component::diff::{Diff, DiffAnnotation, DiffLinePosition, DiffRowAbove, DiffSide};
use kira_ui::controls::{TINT, Tone, tint};
use kira_ui::icon::icon;
use kira_ui::overlay::tooltip;

use super::DiffView;

const ROW_HEIGHT: f32 = kira_ui::tokens::lengths::CONTROL_H_SM;

/// The test ids a spec reads the marks by.
#[derive(Clone, Copy, Default)]
pub struct DiffMarkIds {
    /// A marked line number.
    pub number: &'static str,
    /// The mark that stands in for the number under the pointer.
    pub add: &'static str,
    /// A row's button.
    pub row: &'static str,
    /// A reviewed line's place in the margin.
    pub rail: &'static str,
}

/// A button on a row of its own before one line, over the modified side.
#[derive(Clone, PartialEq)]
pub struct DiffRow {
    pub side: DiffSide,
    pub line: usize,
    pub done: bool,
    pub hint: SharedString,
}

/// A card under a line of the modified side.
#[derive(Clone)]
pub struct DiffNote {
    pub line: usize,
    pub view: AnyView,
}

#[derive(Clone, Default)]
pub struct DiffMarks {
    pub ids: DiffMarkIds,
    pub notes: Vec<DiffNote>,
    /// Lines of the modified side whose numbers are tinted, with the text shown over each.
    pub numbers: BTreeMap<usize, SharedString>,
    /// The hint of the mark offered on the hovered line's number; `None` offers none.
    pub add: Option<SharedString>,
    /// Whether a right click asks the host for a menu.
    pub menu: bool,
    pub rows: Vec<DiffRow>,
    /// Lines of the modified side with a rail in the margin, as first and last.
    pub rail: Vec<(usize, usize)>,
}

impl DiffMarks {
    pub(super) fn railed(&self, line: usize) -> bool {
        self.rail
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&line))
    }
}

/// What the user did on a mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiffLineAction {
    /// A marked number or the add mark, on this line of the modified side.
    Number(usize),
    /// The button of the row at this index of [`DiffMarks::rows`].
    Row(usize),
    /// A menu asked at `at` over these lines of the modified side.
    Menu {
        at: Point<Pixels>,
        start: usize,
        end: usize,
    },
}

/// The line whose number shows the add mark.
pub(super) fn offered(marks: &DiffMarks, hovered: Option<(DiffSide, usize)>) -> Option<usize> {
    match hovered {
        Some((DiffSide::Modified, line))
            if marks.add.is_some() && !marks.numbers.contains_key(&line) =>
        {
            Some(line)
        }
        _ => None,
    }
}

pub(super) fn apply(
    diff: Diff,
    marks: &Rc<DiffMarks>,
    hovered: Option<(DiffSide, usize)>,
    path: &SharedString,
    inline: bool,
    view: &Entity<DiffView>,
) -> Diff {
    let note_id = |line: usize| ElementId::NamedInteger("diff-note".into(), line as u64);
    let notes = marks.notes.iter().map(|note| {
        let at = DiffLinePosition::new(path.clone(), DiffSide::Modified, note.line);
        DiffAnnotation::line(note_id(note.line), at).bare()
    });
    let held = marks.clone();
    let diff = diff
        .annotations(notes)
        .render_annotation(move |annotation, _, _| {
            let found = held
                .notes
                .iter()
                .find(|note| note_id(note.line) == *annotation.id());
            // The change map lies over the right edge.
            div()
                .w_full()
                .pr(px(DIFF_RULER_LANE_W * 2.0))
                .children(found.map(|note| note.view.clone()))
        });
    let rows = marks.rows.iter().enumerate().map(|(index, row)| {
        let at = DiffLinePosition::new(path.clone(), row.side, row.line);
        row_above(index, at, row.clone(), inline, view.clone())
    });
    let railed = marks.clone();
    let diff = diff.rows_above(rows).line_edge(move |position| {
        let on = position.side() == DiffSide::Modified && railed.railed(position.line());
        on.then(|| Tone::Ok.colour().hsla())
    });
    let (held, view) = (marks.clone(), view.clone());
    let offered = offered(marks, hovered);
    diff.line_number_content(move |position, _, _| {
        if position.side() != DiffSide::Modified {
            return None;
        }
        number(&held, position.line(), offered, &view)
    })
}

fn row_above(
    index: usize,
    at: DiffLinePosition,
    row: DiffRow,
    inline: bool,
    view: Entity<DiffView>,
) -> DiffRowAbove {
    let id = ElementId::NamedInteger("diff-row".into(), index as u64);
    DiffRowAbove::new(id.clone(), at, move |window, cx| {
        let view = view.clone();
        let glyph = match row.done {
            true => "pass-filled",
            false => "circle-large-outline",
        };
        // The whole half is the target, over the side a mark speaks of.
        let focus = focus_for(&format!("diff-row-{index}").into(), window, cx);
        let emit: Press = Rc::new(move |_, cx| {
            view.update(cx, |_, cx| cx.emit(DiffLineAction::Row(index)));
        });
        let face = Face::new(FaceKind::Control);
        let button = press(id.clone(), &focus, face, Some(emit))
            .aria_label(row.hint.clone())
            .flex_1()
            .flex()
            .items_center()
            .pad_x(Space::S4)
            .delayed_tooltip(tooltip(row.hint.clone(), None))
            .child(icon(glyph));
        div()
            .flex()
            .w_full()
            .h(px(ROW_HEIGHT))
            .children((!inline).then(|| div().flex_1()))
            .child(button)
    })
}

fn number(
    marks: &DiffMarks,
    line: usize,
    offered: Option<usize>,
    view: &Entity<DiffView>,
) -> Option<AnyElement> {
    let tinted = marks.numbers.get(&line);
    if tinted.is_none() && offered != Some(line) {
        return None;
    }
    let hint = tinted.cloned().or_else(|| marks.add.clone())?;
    let view = view.clone();
    let cell = div()
        .id(ElementId::NamedInteger("diff-number".into(), line as u64))
        .size_full()
        .flex()
        .items_center()
        .justify_end()
        .delayed_tooltip(tooltip(hint, None))
        // The mark takes no focus, as in the web's editor gutter.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(move |_: &ClickEvent, _, cx| {
            view.update(cx, |_, cx| cx.emit(DiffLineAction::Number(line)));
        });
    Some(match tinted {
        Some(_) => cell
            .bg(tint(Tone::Info.colour(), TINT))
            .text_color(Tone::Info.colour().hsla())
            .child(line.to_string())
            .into_any_element(),
        None => cell.child(icon("add")).into_any_element(),
    })
}
