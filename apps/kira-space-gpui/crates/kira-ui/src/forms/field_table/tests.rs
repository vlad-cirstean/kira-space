use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use gpui_component::input::TextareaState;

use super::{Column, FieldRow, FieldTable, FieldTableSpec};
use crate::forms::{Offer, Offers, SuggestSource};

struct Host(Entity<FieldTable>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = div().size_full().child(self.0.clone());
        #[cfg(feature = "record")]
        let body = crate::mark::record::frame(body.into_element());
        body
    }
}

/// Offers `host` for a word inside `{{`.
struct Variables;

impl SuggestSource for Variables {
    fn offers(&self, text: &str, caret: usize, _: bool, _: &mut gpui::App) -> Option<Offers> {
        let before = text.get(..caret)?;
        let from = before.rfind("{{")? + 2;
        let word = &before[from..];
        let fits = !word.is_empty() && "host".starts_with(word) && word != "host";
        fits.then(|| Offers {
            from,
            to: caret,
            offers: vec![Offer::new("host")],
        })
    }
}

fn table<'a>(
    spec: FieldTableSpec,
    rows: &[FieldRow],
    cx: &'a mut TestAppContext,
) -> (Entity<FieldTable>, &'a mut VisualTestContext) {
    cx.update(|app| {
        gpui_component::init(app);
        app.set_reduce_motion(true);
    });
    let rows = rows.to_vec();
    let (host, cx) = cx.add_window_view(|window, cx| {
        Host(cx.new(|cx| {
            let mut table = FieldTable::new(spec, window, cx);
            table.set_rows(&rows, window, cx);
            table
        }))
    });
    cx.run_until_parked();
    let table = host.read_with(cx, |host, _| host.0.clone());
    (table, cx)
}

fn row(name: &str, value: &str) -> FieldRow {
    FieldRow {
        name: name.into(),
        value: value.into(),
        enabled: true,
        ..FieldRow::default()
    }
}

fn input(
    table: &Entity<FieldTable>,
    at: usize,
    column: Column,
    cx: &mut VisualTestContext,
) -> Entity<TextareaState> {
    table.read_with(cx, |t, _| t.rows[at].cell(column).input.clone())
}

fn focus(input: &Entity<TextareaState>, caret: usize, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.set_selected_range(caret..caret, cx);
            input.focus(window, cx);
        });
    });
    cx.run_until_parked();
}

fn focused(input: &Entity<TextareaState>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| input.read(cx).focus_handle(cx).is_focused(window))
}

#[gpui::test]
fn saved_line_breaks_and_tabs_outlive_an_edit_elsewhere(cx: &mut TestAppContext) {
    let rows = [row("body", "one\ntwo\tthree"), row("other", "x")];
    let (table, cx) = table(FieldTableSpec::default(), &rows, cx);
    let other = input(&table, 1, Column::Value, cx);
    focus(&other, 1, cx);
    cx.simulate_input("y");
    let read = table.read_with(cx, |t, cx| t.rows(cx));
    assert_eq!(read[0].value, "one\ntwo\tthree");
    assert_eq!(read[1].value, "xy");

    // Tab leaves the cell and writes nothing into it.
    cx.simulate_keystrokes("tab");
    assert!(!focused(&other, cx));
    assert_eq!(table.read_with(cx, |t, cx| t.rows(cx))[1].value, "xy");
}

#[gpui::test]
fn a_row_keeps_its_id_when_one_like_it_is_removed(cx: &mut TestAppContext) {
    let rows = [row("file", ""), row("file", ""), row("file", "")];
    let (table, cx) = table(FieldTableSpec::default(), &rows, cx);
    let ids = |cx: &mut VisualTestContext| {
        table.read_with(cx, |t, cx| {
            t.rows(cx).iter().map(|r| r.id).collect::<Vec<_>>()
        })
    };
    let before = ids(cx);
    table.update(cx, |t, cx| t.remove(1, cx));
    assert_eq!(ids(cx), [before[0], before[2]]);

    // The host's own order moves the cells with their rows.
    let mut swapped = table.read_with(cx, |t, cx| t.rows(cx));
    swapped.reverse();
    let first = input(&table, 1, Column::Name, cx);
    cx.update(|window, cx| table.update(cx, |t, cx| t.set_rows(&swapped, window, cx)));
    assert_eq!(ids(cx), [before[2], before[0]]);
    assert_eq!(input(&table, 0, Column::Name, cx), first);
}

#[gpui::test]
fn accept_after_the_caret_moved_keeps_the_text(cx: &mut TestAppContext) {
    let spec = FieldTableSpec {
        value_source: Some(Rc::new(|_| Rc::new(Variables))),
        ..FieldTableSpec::default()
    };
    let (table, cx) = table(spec, &[row("url", "{{}}/users")], cx);
    let value = input(&table, 0, Column::Value, cx);
    let read = |cx: &mut VisualTestContext| value.read_with(cx, |i, _| i.value().to_string());

    focus(&value, 2, cx);
    cx.simulate_input("ho");
    cx.simulate_keystrokes("end tab");
    assert_eq!(read(cx), "{{ho}}/users");

    focus(&value, 4, cx);
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("o");
    cx.simulate_keystrokes("home tab");
    assert_eq!(read(cx), "{{ho}}/users");

    // Still on the word, so the key still takes the offer.
    focus(&value, 4, cx);
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("o");
    cx.simulate_keystrokes("tab");
    assert_eq!(read(cx), "{{host}}/users");
}

#[gpui::test]
fn arrows_step_over_a_value_the_host_draws(cx: &mut TestAppContext) {
    let spec = FieldTableSpec {
        show_descriptions: true,
        value_cell: Some(Rc::new(|_, trailing, _, _| {
            (!trailing).then(|| div().into_any_element())
        })),
        ..FieldTableSpec::default()
    };
    let (table, cx) = table(spec, &[row("part", "")], cx);
    let name = input(&table, 0, Column::Name, cx);
    let description = input(&table, 0, Column::Description, cx);
    focus(&name, 4, cx);
    cx.simulate_keystrokes("right");
    assert!(focused(&description, cx));
    cx.simulate_keystrokes("left");
    assert!(focused(&name, cx));
}

#[cfg(feature = "record")]
#[gpui::test]
fn the_table_and_its_cells_answer_to_the_names_specs_use(cx: &mut TestAppContext) {
    let spec = FieldTableSpec {
        prefix: "http-header".into(),
        container_testid: "http-headers-table".into(),
        name_label: "Name".into(),
        value_label: "Value".into(),
        value_source: Some(Rc::new(|_| Rc::new(Variables))),
        ..FieldTableSpec::default()
    };
    use crate::mark::record::{self, find};
    record::reset();
    let (_, cx) = table(spec, &[row("a", "b")], cx);
    cx.run_until_parked();
    let roots = record::tree();
    assert!(find(&roots, "http-headers-table").is_some());
    let label = |testid: &str| {
        let node = find(&roots, testid).expect("cell");
        node.label.clone()
    };
    assert_eq!(label("http-header-name").as_deref(), Some("Name"));
    assert_eq!(label("http-header-value").as_deref(), Some("Value"));
}
