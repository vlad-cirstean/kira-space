//! The widths of a table's sized columns: a default each, what the reader set, and the grips that
//! set them.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    App, Axis, ClickEvent, DragMoveEvent, ElementId, FocusHandle, IntoElement, Pixels, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, px,
};

use crate::mark::mark;
use crate::panel::{GripKey, GripPaint, resize_grip};
use crate::scale::COLUMN_KEY_STEP;

type OnStep = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type OnReset = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a grip's drag carries: its own focus handle, which names the table and the column, since
/// every `on_drag_move` of this type hears every table's drag.
#[derive(Clone)]
pub struct ColumnDrag(FocusHandle);

/// The grip of one sized column, as its head cell draws it.
pub struct ColumnGrip {
    column: SharedString,
    testid: SharedString,
    label: SharedString,
    focus: FocusHandle,
    width: f32,
    min: f32,
    max: Option<f32>,
    key_step: f32,
    thickness: Option<f32>,
    on_step: OnStep,
    on_reset: Option<OnReset>,
}

impl ColumnGrip {
    pub(super) fn width(&self) -> Pixels {
        px(self.width)
    }

    /// Runs on a double click, for the host to [`ColumnSizes::reset`].
    #[must_use]
    pub fn on_reset(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(f));
        self
    }

    /// Paints the grip `wide` instead of the usual hit width.
    #[must_use]
    pub fn thickness(mut self, wide: f32) -> Self {
        self.thickness = Some(wide);
        self
    }

    /// The grip, for a head cell that is `relative`. A table draws it through
    /// [`crate::table::TableColumn::sized`].
    pub fn element(self) -> impl IntoElement {
        let step = self.on_step;
        let (by_key, max) = (self.key_step, self.max);
        let id = ElementId::Name(format!("{}:{}", self.testid, self.column).into());
        let mut grip = resize_grip(
            (Axis::Horizontal, GripPaint::Whole),
            id,
            self.label.clone(),
            &self.focus,
            ColumnDrag(self.focus.clone()),
            move |key, window, cx| {
                let by = match key {
                    GripKey::Back => -by_key,
                    GripKey::On => by_key,
                    // Past either bound, which `ColumnSizes::step` holds the width to.
                    GripKey::Home => f32::MIN,
                    GripKey::End if max.is_some() => f32::MAX,
                    GripKey::End => return,
                };
                step(by, window, cx);
            },
        );
        if let Some(wide) = self.thickness {
            grip = grip.w(px(wide));
        }
        if let Some(reset) = self.on_reset {
            grip = grip.on_click(move |event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    reset(window, cx);
                }
            });
        }
        let marked = mark(self.testid, grip)
            .focus(&self.focus)
            .role(Role::Splitter, self.label)
            .data("valuenow", self.width.round().to_string())
            .data("valuemin", self.min.round().to_string());
        match self.max {
            Some(max) => marked.data("valuemax", max.round().to_string()),
            None => marked,
        }
    }
}

struct SizedColumn {
    id: SharedString,
    default: f32,
    focus: FocusHandle,
}

/// Sized columns that sit side by side, `lead` from the table's left edge.
pub struct ColumnSizes {
    columns: Vec<SizedColumn>,
    lead: f32,
    min: f32,
    max: Option<f32>,
    key_step: f32,
    set: BTreeMap<String, f32>,
}

impl ColumnSizes {
    /// `columns` as `(id, default width)` in display order; `saved` is an earlier [`Self::widths`].
    pub fn new(
        columns: impl IntoIterator<Item = (impl Into<SharedString>, f32)>,
        lead: f32,
        min: f32,
        saved: BTreeMap<String, f32>,
        cx: &mut App,
    ) -> Self {
        let columns = columns
            .into_iter()
            .map(|(id, default)| SizedColumn {
                id: id.into(),
                default,
                focus: cx.focus_handle().tab_stop(true),
            })
            .collect();
        Self {
            columns,
            lead,
            min,
            max: None,
            key_step: COLUMN_KEY_STEP,
            set: saved,
        }
    }

    /// No column grows past `max`, and a grip's End key takes it.
    #[must_use]
    pub fn up_to(mut self, max: f32) -> Self {
        self.max = Some(max);
        self
    }

    /// The width change of one arrow key.
    #[must_use]
    pub fn key_step(mut self, step: f32) -> Self {
        self.key_step = step;
        self
    }

    /// Forgets what the reader set for column `id`.
    pub fn reset(&mut self, id: &str) {
        self.set.remove(id);
    }

    fn held(&self, width: f32) -> f32 {
        let width = width.max(self.min);
        self.max.map_or(width, |max| width.min(max))
    }

    pub fn width(&self, id: &str) -> f32 {
        let default = || {
            let column = self.columns.iter().find(|column| column.id.as_ref() == id);
            column.map_or(self.min, |column| column.default)
        };
        self.set.get(id).copied().unwrap_or_else(default)
    }

    /// The widths the reader set, by column id.
    pub fn widths(&self) -> &BTreeMap<String, f32> {
        &self.set
    }

    pub fn step(&mut self, id: &str, by: f32) {
        let width = self.held(self.width(id) + by);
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
        let start = self.lead + before.map(|column| self.width(&column.id)).sum::<f32>();
        let x = f32::from(event.event.position.x - event.bounds.origin.x);
        let width = self.held((x - start).round());
        self.set.insert(self.columns[at].id.to_string(), width);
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
        let column = self
            .columns
            .iter()
            .find(|column| column.id.as_ref() == id)?;
        Some(ColumnGrip {
            column: column.id.clone(),
            testid: testid.into(),
            label: label.into(),
            focus: column.focus.clone(),
            width: self.width(id),
            min: self.min,
            max: self.max,
            key_step: self.key_step,
            thickness: None,
            on_step: Rc::new(on_step),
            on_reset: None,
        })
    }
}
