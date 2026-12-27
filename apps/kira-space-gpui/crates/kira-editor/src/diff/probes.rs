//! The library draws rows of two cells, so no element holds one side: a spec reads and clicks
//! unseen boxes laid over the rows as drawn, whose clicks fall through to them.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, HighlightStyle, Hsla, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, div, point, px, size,
};
use gpui_component::diff::{DiffBox, DiffBoxKind, DiffSide};
use kira_ui::controls::Tone;
use kira_ui::mark::{mark, text};
use kira_ui::roots::roots_at;
use kira_ui::style::unpainted;

use super::DiffMarks;

/// What the diff reported in the frame being drawn.
pub(super) type Boxes = Rc<RefCell<Vec<DiffBox>>>;

pub(super) struct Sides {
    pub(super) original: SharedString,
    pub(super) modified: SharedString,
    pub(super) inline: bool,
    /// The original side's share of the width.
    pub(super) split: f32,
    /// The caret's line, when it is on the modified side.
    pub(super) active: Option<usize>,
    pub(super) marks: Rc<DiffMarks>,
    /// The colours the diff paints its text and its line numbers in.
    pub(super) ink: Hsla,
    pub(super) number_ink: Hsla,
    /// The line whose number shows the add mark.
    pub(super) offered: Option<usize>,
}

impl Sides {
    fn line(&self, side: DiffSide, line: usize) -> &str {
        let text = match side {
            DiffSide::Original => &self.original,
            DiffSide::Modified => &self.modified,
        };
        text.lines().nth(line.saturating_sub(1)).unwrap_or_default()
    }
}

fn placed(at: Bounds<Pixels>, within: Bounds<Pixels>) -> gpui::Div {
    div()
        .absolute()
        .left(at.origin.x - within.origin.x)
        .top(at.origin.y - within.origin.y)
        .w(at.size.width)
        .h(at.size.height)
}

/// The box around every line, so its middle is on one.
fn around(boxes: &[Bounds<Pixels>]) -> Option<Bounds<Pixels>> {
    boxes.iter().copied().reduce(|all, next| all.union(&next))
}

/// A line number's text, under the mark its line carries.
fn marked(sides: &Sides, side: DiffSide, number: usize) -> AnyElement {
    let marks = &sides.marks;
    let (testid, ink) = match side {
        DiffSide::Modified if marks.numbers.contains_key(&number) => {
            (Some(marks.ids.number), Tone::Info.colour().hsla())
        }
        // The add mark is painted in place of the number.
        DiffSide::Modified if sides.offered == Some(number) => {
            (Some(marks.ids.add), kira_ui::mark::unseen())
        }
        _ => (None, sides.number_ink),
    };
    let label = div()
        .text_color(ink)
        .child(text(number.to_string()))
        .into_any_element();
    match testid {
        Some(testid) => mark(testid, div().size_full().child(label)).into_any_element(),
        None => label,
    }
}

/// A line as drawn: where, its text and the ranges painted in a colour of their own.
type Drawn = (Bounds<Pixels>, String, Vec<(Range<usize>, Hsla)>);

fn lines(at: Vec<Drawn>, within: Bounds<Pixels>, deleted: bool) -> Option<AnyElement> {
    let all = around(&at.iter().map(|(bounds, ..)| *bounds).collect::<Vec<_>>())?;
    let rows = at.into_iter().map(|(bounds, line, colours)| {
        let colours = colours.into_iter().map(|(range, colour)| {
            let style = HighlightStyle {
                color: Some(colour),
                ..Default::default()
            };
            (range, style)
        });
        let line = text(line).highlights(colours);
        mark("editor-line", placed(bounds, all).child(line))
    });
    let container = mark("editor-lines", placed(all, within).children(rows));
    Some(match deleted {
        true => container.data("diff", "delete").into_any_element(),
        false => container.into_any_element(),
    })
}

/// One side's marks, over the part of the diff it is drawn in.
fn pane(side: DiffSide, within: Bounds<Pixels>, boxes: &[DiffBox], sides: &Sides) -> AnyElement {
    let mine = |bounds: &Bounds<Pixels>| {
        sides.inline || (bounds.center().x < within.right() && bounds.center().x >= within.left())
    };
    let (mut kept, mut deleted, mut other) = (Vec::new(), Vec::new(), Vec::new());
    let mut rail = Vec::new();
    for found in boxes {
        match &found.kind {
            DiffBoxKind::Line {
                position,
                changed,
                inline,
                colours,
            } if mine(&found.bounds) => {
                let line = sides.line(position.side(), position.line()).to_owned();
                let gone = position.side() == DiffSide::Original;
                if *inline && gone {
                    let cell = placed(found.bounds, within);
                    other.push(mark("diff-char-delete", cell).into_any_element());
                }
                if sides.inline && *changed && gone {
                    deleted.push((found.bounds, line, colours.clone()));
                    continue;
                }
                if *changed {
                    let kind = if gone { "delete" } else { "insert" };
                    let cell = placed(found.bounds, within);
                    other.push(
                        mark("diff-line", cell)
                            .data("diff", kind)
                            .into_any_element(),
                    );
                }
                kept.push((found.bounds, line, colours.clone()));
            }
            DiffBoxKind::Number { position } if mine(&found.bounds) => {
                if position.side() != side {
                    continue;
                }
                let number = position.line();
                let label = marked(sides, side, number);
                if side == DiffSide::Modified && sides.marks.railed(number) {
                    rail.push(found.bounds);
                }
                let cell = placed(found.bounds, within).child(label);
                let numbers = mark("editor-line-numbers", cell);
                let active = sides.active == Some(number) && side == DiffSide::Modified;
                other.push(match active {
                    true => numbers.data("active", "true").into_any_element(),
                    false => numbers.into_any_element(),
                });
            }
            // A fold spans both sides: each takes its own half.
            DiffBoxKind::Fold => {
                let half = found.bounds.intersect(&within);
                let link = boxes.iter().find(|link| {
                    link.kind == DiffBoxKind::FoldLink && half.contains(&link.bounds.center())
                });
                let link = link.map(|link| mark("diff-hidden-link", placed(link.bounds, half)));
                let fold = placed(half, within).children(link);
                other.push(mark("diff-hidden-lines", fold).into_any_element());
            }
            DiffBoxKind::RowAbove { position } if side == DiffSide::Modified => {
                let row = sides
                    .marks
                    .rows
                    .iter()
                    .find(|row| row.side == position.side() && row.line == position.line());
                if let Some(row) = row {
                    let half = found.bounds.intersect(&within);
                    let review = if row.done { "reviewed" } else { "actionable" };
                    let button = mark(sides.marks.ids.row, placed(half, within));
                    other.push(button.data("review", review).into_any_element());
                }
            }
            _ => {}
        }
    }
    if let Some(all) = around(&rail) {
        let lines = rail
            .into_iter()
            .map(|bounds| mark(sides.marks.ids.rail, placed(bounds, all)));
        let margin = mark("editor-margin", placed(all, within).children(lines));
        other.push(margin.into_any_element());
    }
    let testid = match side {
        DiffSide::Original => "diff-original",
        DiffSide::Modified => "diff-modified",
    };
    // Not drawn: the recorded colours are the ones the diff paints.
    let area = unpainted(div())
        .w(within.size.width)
        .h(within.size.height)
        .relative()
        .text_color(sides.ink)
        .children(lines(kept, within, false))
        .children(lines(deleted, within, true))
        .children(other);
    mark(testid, area).into_any_element()
}

/// The side of a diff drawn in one column: a file that is new or gone has lines of one side,
/// across the whole width.
fn only_side(boxes: &[DiffBox], area: Bounds<Pixels>, split: f32) -> Option<DiffSide> {
    let mut sides = boxes.iter().filter_map(|found| match &found.kind {
        DiffBoxKind::Line { position, .. } => Some((position.side(), found.bounds.origin.x)),
        _ => None,
    });
    let (side, left) = sides.next()?;
    // A column of its own side never starts left of the split on the modified side, nor
    // ends right of it on the original one.
    let alone = sides.all(|(other, _)| other == side);
    let middle = area.left() + area.size.width * split;
    let whole = match side {
        DiffSide::Modified => left < middle,
        DiffSide::Original => boxes.iter().any(|found| found.bounds.right() > middle),
    };
    (alone && whole).then_some(side)
}

/// Laid after the diff, so it reads what the rows of this frame reported.
pub(super) fn overlay(boxes: Boxes, sides: Sides) -> impl IntoElement {
    roots_at(move |area, _, _| {
        let mut found: Vec<DiffBox> = boxes.borrow_mut().drain(..).collect();
        found.retain(|b| area.contains(&b.bounds.center()));
        let old = area.size.width * sides.split;
        let panes = match (sides.inline, only_side(&found, area, sides.split)) {
            (true, _) => vec![(DiffSide::Modified, area)],
            (false, Some(side)) => vec![(side, area)],
            (false, None) => vec![
                (
                    DiffSide::Original,
                    Bounds::new(area.origin, size(old, area.size.height)),
                ),
                (
                    DiffSide::Modified,
                    Bounds::new(
                        area.origin + point(old, px(0.)),
                        size(area.size.width - old, area.size.height),
                    ),
                ),
            ],
        };
        panes
            .into_iter()
            .map(|(side, within)| (pane(side, within, &found, &sides), within))
            .collect()
    })
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
