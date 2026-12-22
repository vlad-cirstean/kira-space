//! GPUI grid experiment: can `gpui-component`'s table replace SlickGrid for query results.
//!
//! A library, so an in-process host builds the same view as the `grid` binary.

#[cfg(feature = "bench")]
mod bench;
mod check;
mod clipboard;
mod grid;
mod sidecar;
mod source;

use gpui::{App, AppContext as _, Entity, Window};
use gpui_component::{ActiveTheme as _, table::TableState};
use harness::Tokens;

use grid::GridDelegate;
pub use grid::GridView;
use sidecar::SidecarSource;
use source::{Fixture, Source, Synthetic};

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

pub struct Args {
    rows: usize,
    scroll: Scroll,
    state: State,
    check: bool,
    bench: bool,
    sidecar: Option<String>,
    fixture: Option<String>,
    status_bar: bool,
    select: Option<Cells>,
    edit: Option<(usize, usize)>,
}

type Cells = ((usize, usize), (usize, usize));

/// `argv` without the program name. Exits with the usage text on a bad argument.
pub fn parse_args(argv: impl IntoIterator<Item = String>) -> Args {
    let mut args = Args {
        rows: 1_000_000,
        scroll: Scroll::Top,
        state: State::Plain,
        check: false,
        bench: false,
        sidecar: None,
        fixture: None,
        status_bar: true,
        select: None,
        edit: None,
    };
    let mut it = argv.into_iter();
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
            "--bench" => args.bench = true,
            "--sidecar" => args.sidecar = Some(it.next().unwrap_or_else(usage)),
            "--fixture" => args.fixture = Some(it.next().unwrap_or_else(usage)),
            "--no-status" => args.status_bar = false,
            "--select" => {
                args.select = Some(it.next().and_then(|v| cells(&v)).unwrap_or_else(usage))
            }
            "--edit" => args.edit = Some(it.next().and_then(|v| pair(&v)).unwrap_or_else(usage)),
            _ => usage(),
        }
    }
    args
}

/// `row,column`, both from 0.
fn pair(text: &str) -> Option<(usize, usize)> {
    let (row, col) = text.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

/// `row,column:row,column`: anchor and lead.
fn cells(text: &str) -> Option<Cells> {
    let (anchor, lead) = text.split_once(':')?;
    Some((pair(anchor)?, pair(lead)?))
}

fn usage<T>() -> T {
    eprintln!(
        "usage: grid [--rows N] [--scroll top|middle|bottom] [--state selection|editor] [--check] [--bench] [--sidecar URL | --fixture FILE] [--no-status] [--select R,C:R,C] [--edit R,C]"
    );
    std::process::exit(2)
}

/// The view the `grid` binary shows. Needs `gpui_component` initialised and `Tokens` as a global.
pub fn build(args: Args, window: &mut Window, cx: &mut App) -> Entity<GridView> {
    let data_font = cx.theme().mono_font_family.clone();
    let source = match (&args.sidecar, &args.fixture) {
        (Some(url), _) => match SidecarSource::connect(url) {
            Ok(s) => Source::Sidecar(s),
            Err(message) => {
                eprintln!("grid: cannot reach the sidecar at {url}: {message}");
                std::process::exit(1);
            }
        },
        (None, Some(path)) => match Fixture::load(path) {
            Ok(f) => Source::Fixture(f),
            Err(message) => {
                eprintln!("grid: cannot load the fixture: {message}");
                std::process::exit(1);
            }
        },
        (None, None) => Source::Synthetic(Synthetic::new(args.rows)),
    };
    let rows = source.row_count();
    grid::bind_keys(cx);
    let focus = cx.focus_handle();
    let delegate = GridDelegate::new(source, cx.global::<Tokens>(), data_font, focus);
    let table = cx.new(|cx| {
        let mut state = TableState::new(delegate, window, cx)
            .cell_selectable(false)
            .row_selectable(false)
            .col_selectable(false)
            .col_movable(false);
        state.loop_selection = false;
        if let Some((anchor, lead)) = args.select {
            grid::select_range(&mut state, anchor, lead, cx);
        }
        if let Some((row, col)) = args.edit {
            grid::select_cell(&mut state, row, col, cx);
            grid::start_edit(&mut state, row, col, window, cx);
        }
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
    let view = cx.new(|cx| GridView::new(table, args.status_bar, cx));
    if args.check {
        check::run(view.clone(), window, cx);
    }
    if args.bench {
        #[cfg(feature = "bench")]
        bench::run(view.clone(), window, cx);
        #[cfg(not(feature = "bench"))]
        {
            eprintln!("grid: --bench needs --features bench");
            std::process::exit(2);
        }
    }
    view
}
