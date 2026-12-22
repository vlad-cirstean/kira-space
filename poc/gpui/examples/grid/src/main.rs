//! GPUI grid experiment: can `gpui-component`'s table replace SlickGrid for query results.

mod check;
mod clipboard;
mod grid;
mod source;

use gpui::{AppContext as _, Window};
use gpui_component::{ActiveTheme as _, table::TableState};
use harness::Tokens;

use grid::{GridDelegate, GridView};
use source::{Source, Synthetic};

#[derive(Clone, Copy)]
enum Scroll {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Plain,
    Selection,
    Editor,
}

struct Args {
    rows: usize,
    scroll: Scroll,
    state: State,
    check: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        rows: 1_000_000,
        scroll: Scroll::Top,
        state: State::Plain,
        check: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--rows" => args.rows = it.next().and_then(|v| v.parse().ok()).unwrap_or_else(usage),
            "--scroll" => {
                args.scroll = match it.next().as_deref() {
                    Some("top") => Scroll::Top,
                    Some("middle") => Scroll::Middle,
                    Some("bottom") => Scroll::Bottom,
                    _ => usage(),
                }
            }
            "--state" => {
                args.state = match it.next().as_deref() {
                    Some("selection") => State::Selection,
                    Some("editor") => State::Editor,
                    _ => usage(),
                }
            }
            "--check" => args.check = true,
            _ => usage(),
        }
    }
    args
}

fn usage<T>() -> T {
    eprintln!(
        "usage: grid [--rows N] [--scroll top|middle|bottom] [--state selection|editor] [--check]"
    );
    std::process::exit(2)
}

fn main() {
    let args = parse_args();
    harness::run("grid", move |window: &mut Window, cx| {
        let data_font = cx.theme().mono_font_family.clone();
        let source = Source::Synthetic(Synthetic::new(args.rows));
        grid::bind_keys(cx);
        let focus = cx.focus_handle();
        let delegate = GridDelegate::new(source, cx.global::<Tokens>(), data_font, focus);
        let rows = args.rows;
        let table = cx.new(|cx| {
            let mut state = TableState::new(delegate, window, cx)
                .cell_selectable(false)
                .row_selectable(false)
                .col_selectable(false)
                .col_movable(false);
            state.loop_selection = false;
            match args.state {
                State::Plain => {}
                State::Selection => grid::select_range(&mut state, (2, 4), (5, 7), cx),
                State::Editor => {
                    grid::select_cell(&mut state, 2, 6, cx);
                    grid::start_edit(&mut state, 2, 6, window, cx);
                }
            }
            match args.scroll {
                Scroll::Top => {}
                Scroll::Middle => state.scroll_to_row(rows / 2, cx),
                Scroll::Bottom => state.scroll_to_row(rows.saturating_sub(1), cx),
            }
            state
        });
        let view = cx.new(|cx| GridView::new(table, cx));
        if args.check {
            check::run(view.clone(), window, cx);
        }
        view
    });
}
