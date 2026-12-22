//! `--bench`: scrolls the grid by script and reports `Window::draw` times (render, layout, prepaint
//! and paint into the scene; present and GPU work are not included).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Entity, Window, point, px};
use hdrhistogram::Histogram;

use crate::grid::{GridView, Table};

const WARMUP_FRAMES: usize = 60;
const MEASURED_FRAMES: usize = 600;
/// The SlickGrid spec's fastest wheel step.
const FAST_STEP_PX: f32 = 456.0;
const JUMPS_PER_GRID: f32 = 600.0;

#[derive(Clone, Copy)]
enum Motion {
    Step(f32),
    Jump,
    Idle,
}

const CASES: [(&str, Motion); 4] = [
    ("28 px per frame", Motion::Step(28.0)),
    ("456 px per frame", Motion::Step(FAST_STEP_PX)),
    ("jump 1/600 of the grid per frame", Motion::Jump),
    ("idle repaint", Motion::Idle),
];

struct Sample {
    draws: Histogram<u64>,
    painted: u64,
}

struct Report {
    case: &'static str,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    frames: u64,
    cells_per_frame: f64,
    rss_mib: f64,
}

struct Bench {
    case: usize,
    frame: usize,
    before: Option<Sample>,
    reports: Vec<Report>,
    rows: usize,
}

fn rss_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmRSS:").map(str::to_owned))
        })
        .and_then(|l| {
            l.split_whitespace()
                .next()
                .and_then(|n| n.parse::<f64>().ok())
        })
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

fn sample(table: &Entity<Table>, window: &Window, cx: &App) -> Sample {
    Sample {
        draws: window.frame_duration_snapshot().draw_duration_histogram,
        painted: table.read(cx).delegate().painted(),
    }
}

pub fn run(view: Entity<GridView>, window: &mut Window, cx: &mut App) {
    let table = view.read(cx).table().clone();
    let rows = table.read(cx).delegate().source.row_count();
    let state = Rc::new(RefCell::new(Bench {
        case: 0,
        frame: 0,
        before: None,
        reports: Vec::new(),
        rows,
    }));
    window.on_next_frame(move |window, cx| frame(table, state, window, cx));
}

fn frame(table: Entity<Table>, state: Rc<RefCell<Bench>>, window: &mut Window, cx: &mut App) {
    let finished = {
        let mut b = state.borrow_mut();
        advance(&mut b, &table, window, cx)
    };
    if finished {
        print_reports(&state.borrow());
        std::process::exit(0);
    }
    window.refresh();
    window.on_next_frame(move |window, cx| frame(table, state, window, cx));
}

fn advance(b: &mut Bench, table: &Entity<Table>, window: &Window, cx: &App) -> bool {
    let (name, motion) = CASES[b.case];
    let handle = table.read(cx).vertical_scroll_handle.clone();
    if b.frame == WARMUP_FRAMES {
        b.before = Some(sample(table, window, cx));
    }
    if b.frame == WARMUP_FRAMES + MEASURED_FRAMES {
        let after = sample(table, window, cx);
        let before = b.before.take().expect("sample taken after warm-up");
        let mut draws = after.draws;
        draws.subtract(&before.draws).expect("same histogram shape");
        let frames = draws.len();
        let ms = |ns: u64| ns as f64 / 1e6;
        b.reports.push(Report {
            case: name,
            p50_ms: ms(draws.value_at_quantile(0.5)),
            p95_ms: ms(draws.value_at_quantile(0.95)),
            max_ms: ms(draws.max()),
            frames,
            cells_per_frame: (after.painted - before.painted) as f64 / frames.max(1) as f64,
            rss_mib: rss_mib(),
        });
        b.case += 1;
        b.frame = 0;
        return b.case == CASES.len();
    }
    let travelled = match motion {
        Motion::Step(px_per_frame) => px_per_frame * b.frame as f32,
        Motion::Jump => {
            let content = b.rows as f32 * f32::from(table.read(cx).delegate().row_height());
            content / JUMPS_PER_GRID * b.frame as f32
        }
        Motion::Idle => 0.0,
    };
    let max = f32::from(handle.0.borrow().base_handle.max_offset().y.abs());
    let y = if max > 0.0 {
        travelled.min(max)
    } else {
        travelled
    };
    handle
        .0
        .borrow()
        .base_handle
        .set_offset(point(px(0.0), px(-y)));
    b.frame += 1;
    false
}

fn print_reports(b: &Bench) {
    println!("rows={}", b.rows);
    println!("case | draws | p50 ms | p95 ms | max ms | cells per frame | RSS MiB");
    for r in &b.reports {
        println!(
            "{} | {} | {:.2} | {:.2} | {:.2} | {:.0} | {:.0}",
            r.case, r.frames, r.p50_ms, r.p95_ms, r.max_ms, r.cells_per_frame, r.rss_mib
        );
    }
}
