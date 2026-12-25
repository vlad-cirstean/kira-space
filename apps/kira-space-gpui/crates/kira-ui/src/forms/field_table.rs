//! Rows of name and value behind request parameters, headers and form bodies: a blank row last
//! that becomes real when typed in, an enabled box, a filter and arrow keys between cells. Cells
//! wrap, grow and keep the line breaks of a saved value.

use crate::ThumbsOf as _;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{
    IndentInline, InputEvent, MoveDown, MoveLeft, MoveRight, MoveUp, OutdentInline, TextareaMode,
    TextareaState,
};

use crate::controls::{ButtonSize, ButtonVariant, DATA_FONT, action_button};
use crate::forms::input::field_box;
use crate::forms::{InputSize, SuggestField, SuggestSource, form_checkbox, form_textarea};
use crate::mark::mark;
use crate::tokens::lengths;

/// Rows of a growing cell before it scrolls.
const MAX_CELL_ROWS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldRow {
    /// Stays with the row through typing and removals, so a host can key data of its own by it.
    /// `0` in `set_rows` lets the table pick one.
    pub id: u64,
    pub name: String,
    pub value: String,
    pub description: String,
    pub enabled: bool,
}

impl FieldRow {
    fn blank() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }
}

/// The user changed a row; `FieldTable::rows` has the new state.
pub struct FieldsChanged;

/// The source of a cell's suggestions, told the input of the row's name.
type SourceOf = Rc<dyn Fn(&Entity<TextareaState>) -> Rc<dyn SuggestSource>>;
/// A cell the host draws for the row of an id; `true` for the trailing blank one.
type Cell = Rc<dyn Fn(u64, bool, &mut Window, &mut App) -> Option<AnyElement>>;

/// What a table's cells say and offer. Ids are `<prefix>-row`, `-enabled`, `-name`, `-value`,
/// `-description` and `-remove`, the same on every row.
#[derive(Clone, Default)]
pub struct FieldTableSpec {
    pub prefix: SharedString,
    /// The mark of the whole table; `<prefix>-table` when empty.
    pub container_testid: SharedString,
    /// Accessible names of the cells.
    pub name_label: SharedString,
    pub value_label: SharedString,
    pub description_label: SharedString,
    pub show_enabled: bool,
    pub show_descriptions: bool,
    pub name_placeholder: SharedString,
    pub value_placeholder: SharedString,
    pub description_placeholder: SharedString,
    /// Accessible names of the box and the remove button.
    pub enabled_name: SharedString,
    pub remove_name: SharedString,
    pub name_source: Option<SourceOf>,
    pub value_source: Option<SourceOf>,
    /// Replaces the value input of a row that returns something.
    pub value_cell: Option<Cell>,
    /// Drawn between the value and the remove button.
    pub trailing: Option<Cell>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Name,
    Value,
    Description,
}

impl Column {
    fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Value => "value",
            Self::Description => "description",
        }
    }
}

/// `value` as a web textarea holds it: a lone CR or a CRLF is one line break.
fn breaks(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

struct TextCell {
    input: Entity<TextareaState>,
    /// The host's value, which stays the row's until the user edits the cell.
    given: String,
    suggest: Option<Entity<SuggestField<TextareaMode>>>,
}

struct Row {
    id: u64,
    /// The host drew the value cell, so the value input is not on screen.
    custom_value: bool,
    name: TextCell,
    value: TextCell,
    description: TextCell,
    enabled: bool,
    _changes: [Subscription; 3],
}

impl Row {
    fn cell(&self, column: Column) -> &TextCell {
        match column {
            Column::Name => &self.name,
            Column::Value => &self.value,
            Column::Description => &self.description,
        }
    }

    fn cell_mut(&mut self, column: Column) -> &mut TextCell {
        match column {
            Column::Name => &mut self.name,
            Column::Value => &mut self.value,
            Column::Description => &mut self.description,
        }
    }

    fn read(&self, cx: &App) -> FieldRow {
        let text = |cell: &TextCell| {
            let shown = cell.input.read(cx).value();
            if shown.as_ref() == breaks(&cell.given) {
                cell.given.clone()
            } else {
                shown.to_string()
            }
        };
        FieldRow {
            id: self.id,
            name: text(&self.name),
            value: text(&self.value),
            description: text(&self.description),
            enabled: self.enabled,
        }
    }
}

pub struct FieldTable {
    spec: FieldTableSpec,
    /// The last one is the trailing blank row.
    rows: Vec<Row>,
    filter: String,
    scroll: ScrollHandle,
    next_id: u64,
}

impl EventEmitter<FieldsChanged> for FieldTable {}

impl FieldTable {
    pub fn new(spec: FieldTableSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut table = Self {
            spec,
            rows: Vec::new(),
            filter: String::new(),
            scroll: ScrollHandle::new(),
            next_id: 1,
        };
        table.set_rows(&[], window, cx);
        table
    }

    /// Takes a spec with new words; the rows and their inputs stay.
    pub fn respec(&mut self, spec: FieldTableSpec, cx: &mut Context<Self>) {
        self.spec = spec;
        cx.notify();
    }

    /// The rows without the trailing blank one.
    pub fn rows(&self, cx: &App) -> Vec<FieldRow> {
        let real = self.rows.len().saturating_sub(1);
        self.rows[..real].iter().map(|row| row.read(cx)).collect()
    }

    /// Shows the host's rows. A row keeps its cells and caret while its id stays; an id of `0`
    /// takes the cells at its position.
    pub fn set_rows(&mut self, rows: &[FieldRow], window: &mut Window, cx: &mut Context<Self>) {
        let highest = rows.iter().map(|row| row.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(highest + 1);
        let mut old: Vec<Option<Row>> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(Some)
            .collect();
        for (at, row) in rows.iter().enumerate() {
            let found = if row.id == 0 {
                old.get_mut(at)
                    .filter(|slot| {
                        slot.as_ref()
                            .is_some_and(|o| !rows.iter().any(|r| r.id == o.id))
                    })
                    .and_then(Option::take)
            } else {
                old.iter_mut()
                    .find(|slot| slot.as_ref().is_some_and(|o| o.id == row.id))
                    .and_then(Option::take)
            };
            let made = match found {
                Some(mut kept) => {
                    self.show(&mut kept, row, window, cx);
                    kept
                }
                None => self.row(row, window, cx),
            };
            self.rows.push(made);
        }
        // The blank row that was there stays, unless it just became one of the host's.
        let blank = old.pop().flatten().filter(|o| o.read(cx).name.is_empty());
        let blank = match blank {
            Some(mut kept) => {
                let mut empty = FieldRow::blank();
                empty.id = kept.id;
                self.show(&mut kept, &empty, window, cx);
                kept
            }
            None => self.row(&FieldRow::blank(), window, cx),
        };
        self.rows.push(blank);
        cx.notify();
    }

    fn show(&self, kept: &mut Row, row: &FieldRow, window: &mut Window, cx: &mut Context<Self>) {
        kept.enabled = row.enabled;
        for (column, value) in [
            (Column::Name, &row.name),
            (Column::Value, &row.value),
            (Column::Description, &row.description),
        ] {
            let cell = kept.cell_mut(column);
            cell.given.clone_from(value);
            let (input, value) = (cell.input.clone(), breaks(value));
            if input.read(cx).value() != value.as_str() {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// Shows only the rows whose name or value holds `filter`, whatever the case.
    pub fn set_filter(&mut self, filter: &str, cx: &mut Context<Self>) {
        self.filter = filter.to_lowercase();
        cx.notify();
    }

    pub fn set_show_descriptions(&mut self, show: bool, cx: &mut Context<Self>) {
        self.spec.show_descriptions = show;
        cx.notify();
    }

    fn row(&mut self, row: &FieldRow, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let id = match row.id {
            0 => self.next_id,
            id => id,
        };
        self.next_id = self.next_id.max(id + 1);
        // A cell with suggestions only wraps: Enter submits and never breaks the line.
        let mut input = |value: &str, placeholder: &SharedString, submits: bool| {
            let (value, placeholder) = (breaks(value), placeholder.clone());
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, MAX_CELL_ROWS)
                    .submit_on_enter(submits)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let name = input(
            &row.name,
            &self.spec.name_placeholder,
            self.spec.name_source.is_some(),
        );
        let value = input(
            &row.value,
            &self.spec.value_placeholder,
            self.spec.value_source.is_some(),
        );
        let description = input(&row.description, &self.spec.description_placeholder, false);
        let changes = [&name, &value, &description].map(|input| {
            cx.subscribe_in(input, window, |this, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(input, window, cx);
                }
            })
        });
        let mut cell = |column: Column,
                        given: &str,
                        input: Entity<TextareaState>,
                        source: &Option<SourceOf>| {
            let suggest = source.as_ref().map(|source| {
                let testid = format!("{}-{}", self.spec.prefix, column.id());
                let label = self.label(column);
                let source = source(&name);
                cx.new(|cx| {
                    SuggestField::new(testid, &input, source, window, cx)
                        .label(label)
                        .size(InputSize::Fluid)
                })
            });
            TextCell {
                input,
                given: given.to_owned(),
                suggest,
            }
        };
        Row {
            id,
            custom_value: false,
            value: cell(Column::Value, &row.value, value, &self.spec.value_source),
            description: cell(Column::Description, &row.description, description, &None),
            name: cell(
                Column::Name,
                &row.name,
                name.clone(),
                &self.spec.name_source,
            ),
            enabled: row.enabled,
            _changes: changes,
        }
    }

    fn label(&self, column: Column) -> SharedString {
        match column {
            Column::Name => self.spec.name_label.clone(),
            Column::Value => self.spec.value_label.clone(),
            Column::Description => self.spec.description_label.clone(),
        }
    }

    /// Makes the trailing blank row real and brings the next one, when `id` names it.
    pub fn promote(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows.last().is_some_and(|row| row.id == id) {
            let made = self.row(&FieldRow::blank(), window, cx);
            self.rows.push(made);
            cx.notify();
        }
    }

    /// Typing in the blank row makes it real and brings the next one.
    fn typed(
        &mut self,
        input: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = self.rows.last();
        let in_blank = last.is_some_and(|row| {
            [&row.name, &row.value, &row.description]
                .iter()
                .any(|cell| &cell.input == input)
        });
        if in_blank && !input.read(cx).value().is_empty() {
            let made = self.row(&FieldRow::blank(), window, cx);
            self.rows.push(made);
            // The new row shows up below the one just filled.
            self.scroll.scroll_to_bottom();
        }
        cx.emit(FieldsChanged);
        cx.notify();
    }

    fn toggle(&mut self, at: usize, enabled: bool, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get_mut(at) {
            row.enabled = enabled;
            cx.emit(FieldsChanged);
            cx.notify();
        }
    }

    fn remove(&mut self, at: usize, cx: &mut Context<Self>) {
        if at + 1 < self.rows.len() {
            self.rows.remove(at);
            cx.emit(FieldsChanged);
            cx.notify();
        }
    }

    fn shown(&self, cx: &App) -> Vec<usize> {
        let blank = self.rows.len().saturating_sub(1);
        (0..self.rows.len())
            .filter(|&at| {
                at == blank || self.filter.is_empty() || {
                    let row = self.rows[at].read(cx);
                    row.name.to_lowercase().contains(&self.filter)
                        || row.value.to_lowercase().contains(&self.filter)
                }
            })
            .collect()
    }

    /// The cells of a row that are on screen.
    fn columns(&self, at: usize) -> Vec<Column> {
        let mut columns = vec![Column::Name];
        if !self.rows[at].custom_value {
            columns.push(Column::Value);
        }
        if self.spec.show_descriptions {
            columns.push(Column::Description);
        }
        columns
    }

    /// The focused cell, as its line among the shown rows and its column.
    fn focused(&self, shown: &[usize], window: &Window, cx: &App) -> Option<(usize, Column)> {
        shown.iter().enumerate().find_map(|(line, &at)| {
            self.columns(at).into_iter().find_map(|column| {
                let input = &self.rows[at].cell(column).input;
                let focused = input.read(cx).focus_handle(cx).is_focused(window);
                focused.then_some((line, column))
            })
        })
    }

    /// The rows on screen, and the line and column of the focused cell among them.
    fn current(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(Vec<usize>, usize, Column)> {
        let shown = self.shown(cx);
        let (line, column) = self.focused(&shown, window, cx)?;
        Some((shown, line, column))
    }

    /// Up and Down step rows of one line, Left and Right leave a cell at its ends. `false` lets
    /// the input act.
    fn step(&mut self, rows: isize, cells: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((shown, line, column)) = self.current(window, cx) else {
            return;
        };
        let at = shown[line];
        let cell = self.rows[at].cell(column);
        // An open list takes Up and Down.
        if rows != 0 && cell.suggest.as_ref().is_some_and(|s| s.read(cx).is_open()) {
            return;
        }
        let state = cell.input.read(cx);
        let (caret, selected) = (state.cursor(), state.selected_range());
        let text = state.value();
        let wrapped = || {
            let top = |at: usize| state.range_to_bounds(&(at..at)).map(|b| b.top());
            top(0) != top(text.len())
        };
        if rows != 0 && (text.contains('\n') || wrapped()) {
            return;
        }
        let at_edge = selected.is_empty()
            && ((cells < 0 && caret == 0) || (cells > 0 && caret == text.len()));
        if cells != 0 && !at_edge {
            return;
        }
        let Some(&row) = line.checked_add_signed(rows).and_then(|to| shown.get(to)) else {
            return;
        };
        let x = self.columns(at).iter().position(|&c| c == column);
        let target = x
            .and_then(|x| x.checked_add_signed(cells))
            .and_then(|x| self.columns(row).get(x).copied());
        let Some(column) = target else {
            return;
        };
        let input = self.rows[row].cell(column).input.clone();
        input.update(cx, |input, cx| {
            let end = input.value().len();
            let to = match cells {
                0 => input.value().floor_char_boundary(caret.min(end)),
                1.. => 0,
                _ => end,
            };
            input.set_selected_range(to..to, cx);
            input.focus(window, cx);
        });
        cx.stop_propagation();
    }

    /// Tab leaves a cell; a growing box would indent.
    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((shown, line, column)) = self.current(window, cx) else {
            return;
        };
        let cell = self.rows[shown[line]].cell(column);
        // An open list takes Tab.
        if !back && cell.suggest.as_ref().is_some_and(|s| s.read(cx).is_open()) {
            return;
        }
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        cx.stop_propagation();
    }

    fn cell(&self, at: usize, column: Column) -> AnyElement {
        let cell = self.rows[at].cell(column);
        let field = match &cell.suggest {
            Some(field) => field.clone().into_any_element(),
            None => form_textarea(format!("{}-{}", self.spec.prefix, column.id()), &cell.input)
                .label(self.label(column))
                .size(InputSize::Fluid)
                .font_data()
                .grouped()
                .into_any_element(),
        };
        // Each cell is the web's input group round a bare textarea.
        field_box(true, field)
    }

    fn line(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let prefix = self.spec.prefix.clone();
        let id = self.rows[at].id;
        let trailing = at + 1 == self.rows.len();
        let table = cx.entity().downgrade();
        let check = self.spec.show_enabled.then(|| {
            let table = table.clone();
            form_checkbox(format!("{prefix}-enabled"), self.spec.enabled_name.clone())
                .bare()
                .checked(self.rows[at].enabled)
                .disabled(trailing)
                .on_change(move |on, _, cx| {
                    table.update(cx, |this, cx| this.toggle(at, on, cx)).ok();
                })
        });
        let custom = self
            .spec
            .value_cell
            .as_ref()
            .and_then(|draw| draw(id, trailing, window, cx));
        self.rows[at].custom_value = custom.is_some();
        let value = custom.unwrap_or_else(|| self.cell(at, Column::Value));
        let extra = self
            .spec
            .trailing
            .as_ref()
            .and_then(|draw| draw(id, trailing, window, cx));
        let remove = action_button(format!("{prefix}-remove"))
            .icon("close")
            .name(self.spec.remove_name.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .disabled(trailing)
            .on_press(move |_, cx| {
                table.update(cx, |this, cx| this.remove(at, cx)).ok();
            });
        // Clipped, a cell adds no content width to the row: a growing box would otherwise be
        // measured at a sliver and wrap its text there.
        let column = |weight: f32| {
            let mut el = div().min_w_0().overflow_hidden().flex_basis(px(0.0));
            el.style().flex_grow = Some(weight);
            el
        };
        // An id per row, or every row's buttons share one click state.
        let row = div()
            .id(SharedString::from(format!("{prefix}-row-{id}")))
            .flex()
            .items_center()
            .font_family(DATA_FONT)
            .gap(px(lengths::S_2))
            .children(check)
            .child(column(1.2).child(self.cell(at, Column::Name)))
            .child(column(2.0).child(value))
            .when(self.spec.show_descriptions, |el| {
                el.child(column(1.5).child(self.cell(at, Column::Description)))
            })
            .children(extra)
            .child(remove);
        mark(format!("{prefix}-row"), row).into_any_element()
    }
}

impl Render for FieldTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines: Vec<AnyElement> = self
            .shown(cx)
            .into_iter()
            .map(|at| self.line(at, window, cx))
            .collect();
        let testid = match self.spec.container_testid.is_empty() {
            true => SharedString::from(format!("{}-table", self.spec.prefix)),
            false => self.spec.container_testid.clone(),
        };
        let table = div()
            .id(testid.clone())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(px(lengths::S_2))
            .p(px(lengths::S_3))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.step(-1, 0, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.step(1, 0, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveLeft, window, cx| {
                this.step(0, -1, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveRight, window, cx| {
                this.step(0, 1, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                this.tab(false, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &OutdentInline, window, cx| {
                this.tab(true, window, cx);
            }))
            .children(lines)
            .thumbs_of(&self.scroll);
        mark(testid, table).scroll(&self.scroll)
    }
}

#[cfg(test)]
mod tests;
