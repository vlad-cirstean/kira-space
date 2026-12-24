//! Rows of name and value behind request parameters, headers and form bodies: a blank row last
//! that becomes real when typed in, an enabled box, a filter and arrow keys between cells.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, MoveDown, MoveLeft, MoveRight, MoveUp};

use crate::controls::{ButtonVariant, action_button};
use crate::forms::{SuggestField, SuggestSource, form_checkbox, form_input};
use crate::mark::mark;
use crate::tokens::lengths;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldRow {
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
type SourceOf = Rc<dyn Fn(&Entity<InputState>) -> Rc<dyn SuggestSource>>;
/// A cell the host draws for a row; `true` for the trailing blank one.
type Cell = Rc<dyn Fn(usize, bool, &mut Window, &mut App) -> Option<AnyElement>>;

/// What a table's cells say and offer. Ids are `<prefix>-row`, `-enabled`, `-name`, `-value`,
/// `-description` and `-remove`, the same on every row.
#[derive(Clone, Default)]
pub struct FieldTableSpec {
    pub prefix: SharedString,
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

#[derive(Clone, Copy)]
enum Column {
    Name,
    Value,
    Description,
}

struct TextCell {
    input: Entity<InputState>,
    suggest: Option<Entity<SuggestField>>,
}

struct Row {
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

    fn read(&self, cx: &App) -> FieldRow {
        let text = |cell: &TextCell| cell.input.read(cx).value().to_string();
        FieldRow {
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
}

impl EventEmitter<FieldsChanged> for FieldTable {}

impl FieldTable {
    pub fn new(spec: FieldTableSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut table = Self {
            spec,
            rows: Vec::new(),
            filter: String::new(),
            scroll: ScrollHandle::new(),
        };
        table.set_rows(&[], window, cx);
        table
    }

    /// The rows without the trailing blank one.
    pub fn rows(&self, cx: &App) -> Vec<FieldRow> {
        let real = self.rows.len().saturating_sub(1);
        self.rows[..real].iter().map(|row| row.read(cx)).collect()
    }

    /// Shows the host's rows. Cells that already hold their text keep their caret.
    pub fn set_rows(&mut self, rows: &[FieldRow], window: &mut Window, cx: &mut Context<Self>) {
        self.rows.truncate(rows.len() + 1);
        let blank = FieldRow::blank();
        for (at, row) in rows.iter().chain(std::iter::once(&blank)).enumerate() {
            if at == self.rows.len() {
                let made = self.row(row, window, cx);
                self.rows.push(made);
                continue;
            }
            self.rows[at].enabled = row.enabled;
            for (column, value) in [
                (Column::Name, &row.name),
                (Column::Value, &row.value),
                (Column::Description, &row.description),
            ] {
                let input = self.rows[at].cell(column).input.clone();
                if input.read(cx).value() != value.as_str() {
                    input.update(cx, |input, cx| input.set_value(value.clone(), window, cx));
                }
            }
        }
        cx.notify();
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
        let mut input = |value: &str, placeholder: &SharedString| {
            let (value, placeholder) = (value.to_owned(), placeholder.clone());
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let name = input(&row.name, &self.spec.name_placeholder);
        let value = input(&row.value, &self.spec.value_placeholder);
        let description = input(&row.description, &self.spec.description_placeholder);
        let changes = [&name, &value, &description].map(|input| {
            cx.subscribe_in(input, window, |this, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(input, window, cx);
                }
            })
        });
        let mut cell = |id: &str, input: Entity<InputState>, source: &Option<SourceOf>| {
            let suggest = source.as_ref().map(|source| {
                let testid = format!("{}-{id}", self.spec.prefix);
                let source = source(&name);
                cx.new(|cx| SuggestField::new(testid, &input, source, window, cx))
            });
            TextCell { input, suggest }
        };
        Row {
            value: cell("value", value, &self.spec.value_source),
            description: cell("description", description, &None),
            name: cell("name", name.clone(), &self.spec.name_source),
            enabled: row.enabled,
            _changes: changes,
        }
    }

    /// Typing in the blank row makes it real and brings the next one.
    fn typed(&mut self, input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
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

    fn columns(&self) -> &'static [Column] {
        if self.spec.show_descriptions {
            &[Column::Name, Column::Value, Column::Description]
        } else {
            &[Column::Name, Column::Value]
        }
    }

    /// Up and Down step rows, Left and Right leave a cell at its ends. `false` lets the input act.
    fn step(&mut self, rows: isize, cells: isize, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let columns = self.columns();
        let found = shown.iter().enumerate().find_map(|(line, &at)| {
            columns.iter().enumerate().find_map(|(x, &column)| {
                let cell = self.rows[at].cell(column);
                let focused = cell.input.read(cx).focus_handle(cx).is_focused(window);
                focused.then_some((line, x, cell))
            })
        });
        let Some((line, x, cell)) = found else {
            return;
        };
        // An open list takes Up and Down.
        if rows != 0 && cell.suggest.as_ref().is_some_and(|s| s.read(cx).is_open()) {
            return;
        }
        let state = cell.input.read(cx);
        let (caret, selected) = (state.cursor(), state.selected_range());
        let at_edge = selected.is_empty()
            && ((cells < 0 && caret == 0) || (cells > 0 && caret == state.value().len()));
        if cells != 0 && !at_edge {
            return;
        }
        let target = line
            .checked_add_signed(rows)
            .and_then(|line| shown.get(line))
            .zip(x.checked_add_signed(cells).and_then(|x| columns.get(x)));
        let Some((&row, &column)) = target else {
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

    fn cell(&self, at: usize, column: Column) -> AnyElement {
        let cell = self.rows[at].cell(column);
        let id = match column {
            Column::Name => "name",
            Column::Value => "value",
            Column::Description => "description",
        };
        match &cell.suggest {
            Some(field) => field.clone().into_any_element(),
            None => {
                form_input(format!("{}-{id}", self.spec.prefix), &cell.input).into_any_element()
            }
        }
    }

    fn line(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let prefix = &self.spec.prefix;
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
            .and_then(|draw| draw(at, trailing, window, cx));
        let value = custom.unwrap_or_else(|| self.cell(at, Column::Value));
        let extra = self
            .spec
            .trailing
            .as_ref()
            .and_then(|draw| draw(at, trailing, window, cx));
        let remove = action_button(format!("{prefix}-remove"))
            .icon("close")
            .name(self.spec.remove_name.clone())
            .variant(ButtonVariant::Toolbar)
            .disabled(trailing)
            .on_press(move |_, cx| {
                table.update(cx, |this, cx| this.remove(at, cx)).ok();
            });
        let column = |weight: f32| {
            let mut el = div().min_w_0().flex_basis(px(0.0));
            el.style().flex_grow = Some(weight);
            el
        };
        let row = div()
            .flex()
            .items_center()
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
        div()
            .id(SharedString::from(format!("{}-table", self.spec.prefix)))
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
            .children(lines)
    }
}
