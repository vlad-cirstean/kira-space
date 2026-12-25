//! What a host draws over the modified side of a diff: cards under lines and marks on line numbers.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, ClickEvent, ElementId, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    div,
};
use gpui_component::diff::{Diff, DiffAnnotation, DiffLinePosition, DiffSide};
use kira_ui::controls::{TINT, Tone, tint};
use kira_ui::icon::icon;
use kira_ui::overlay::tooltip;

use super::DiffView;

/// The test ids a spec reads the marks by.
#[derive(Clone, Copy, Default)]
pub struct DiffMarkIds {
    /// A marked line number.
    pub number: &'static str,
    /// The mark that stands in for the number under the pointer.
    pub add: &'static str,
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
}

/// What the user did on a mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiffLineAction {
    /// A marked number or the add mark, on this line of the modified side.
    Number(usize),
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
            div().w_full().children(found.map(|note| note.view.clone()))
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
        .cursor_pointer()
        .tooltip(tooltip(hint, None))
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
