//! The widths of a table's sized columns: a default each, what the reader set, and the grips that
//! set them.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::Axis;
use gpui::{App, DragMoveEvent, FocusHandle, IntoElement, Pixels, SharedString, Window, px};

use crate::mark::mark;
use crate::panel::{GripKey, GripPaint, resize_grip};
use crate::scale::COLUMN_KEY_STEP;

type OnStep = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// What a grip's drag carries: its own focus handle, which names the table and the column, since
/// every `on_drag_move` of this type hears every table's drag.
#[derive(Clone)]
pub struct ColumnDrag(FocusHandle);

/// The grip of one sized column, as its head cell draws it.
pub struct ColumnGrip {
    testid: SharedString,
    label: SharedString,
    focus: FocusHandle,
    width: f32,
    min: f32,
    on_step: OnStep,
}

impl ColumnGrip {
    pub(super) fn width(&self) -> Pixels {
        px(self.width)
    }

    pub(super) fn element(self) -> impl IntoElement {
        let step = self.on_step;
        let grip = resize_grip(
            (Axis::Horizontal, GripPaint::Whole),
            self.testid.clone(),
            self.label,
            &self.focus,
            ColumnDrag(self.focus.clone()),
            move |key, window, cx| {
                let by = match key {
                    GripKey::Back => -COLUMN_KEY_STEP,
                    GripKey::On => COLUMN_KEY_STEP,
                    // Past any floor, which `ColumnSizes::step` holds the width to.
                    GripKey::Home => f32::MIN,
                    // A sized column has no upper bound to take.
                    GripKey::End => return,
                };
                step(by, window, cx);
            },
        );
        mark(self.testid, grip)
            .focus(&self.focus)
            .data("valuenow", self.width.round().to_string())
            .data("valuemin", self.min.round().to_string())
    }
}

struct SizedColumn {
    id: &'static str,
    default: f32,
    focus: FocusHandle,
}

/// Sized columns that sit side by side, `lead` from the table's left edge.
pub struct ColumnSizes {
    columns: Vec<SizedColumn>,
    lead: f32,
    min: f32,
    set: BTreeMap<String, f32>,
}

impl ColumnSizes {
    /// `columns` as `(id, default width)` in display order; `saved` is an earlier [`Self::widths`].
    pub fn new(
        columns: impl IntoIterator<Item = (&'static str, f32)>,
        lead: f32,
        min: f32,
        saved: BTreeMap<String, f32>,
        cx: &mut App,
    ) -> Self {
        let columns = columns
            .into_iter()
            .map(|(id, default)| SizedColumn {
                id,
                default,
                focus: cx.focus_handle().tab_stop(true),
            })
            .collect();
        Self {
            columns,
            lead,
            min,
            set: saved,
        }
    }

    pub fn width(&self, id: &str) -> f32 {
        let default = || {
            let column = self.columns.iter().find(|column| column.id == id);
            column.map_or(self.min, |column| column.default)
        };
        self.set.get(id).copied().unwrap_or_else(default)
    }

    /// The widths the reader set, by column id.
    pub fn widths(&self) -> &BTreeMap<String, f32> {
        &self.set
    }

    pub fn step(&mut self, id: &str, by: f32) {
        let width = (self.width(id) + by).max(self.min);
        self.set.insert(id.to_owned(), width);
    }

    fn dragged(&self, drag: &ColumnDrag) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| column.focus == drag.0)
    }

    pub fn owns(&self, drag: &ColumnDrag) -> bool {
        self.dragged(drag).is_some()
    }

    /// Takes the pointer's place as the dragged column's right edge; `event` is measured on the
    /// table's box. `false`: another table's drag.
    pub fn drag(&mut self, event: &DragMoveEvent<ColumnDrag>, cx: &App) -> bool {
        let Some(at) = self.dragged(event.drag(cx)) else {
            return false;
        };
        let before = self.columns[..at].iter();
        let start = self.lead + before.map(|column| self.width(column.id)).sum::<f32>();
        let x = f32::from(event.event.position.x - event.bounds.origin.x);
        let width = (x - start).round().max(self.min);
        self.set.insert(self.columns[at].id.to_owned(), width);
        true
    }

    /// The grip of column `id`, its head mark `testid` named `label`. `on_step` gets the width
    /// change a key asks for, for the host to [`Self::step`] and save.
    pub fn grip(
        &self,
        id: &str,
        testid: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_step: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Option<ColumnGrip> {
        let column = self.columns.iter().find(|column| column.id == id)?;
        Some(ColumnGrip {
            testid: testid.into(),
            label: label.into(),
            focus: column.focus.clone(),
            width: self.width(id),
            min: self.min,
            on_step: Rc::new(on_step),
        })
    }
}
