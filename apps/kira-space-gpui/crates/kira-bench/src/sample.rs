//! Frame driving, draw times, UI-thread gaps, quiet detection, memory and the printed line.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, PlatformInput, ScrollDelta, ScrollEvent, Task, point, px,
};
use hdrhistogram::Histogram;

use crate::env::{HEIGHT, WIDTH};

const WARMUP_FRAMES: usize = 60;
const MEASURED_FRAMES: usize = 600;
/// The web grid spec's slowest and fastest wheel steps.
const STEPS: [(&str, f32); 2] = [("28 px per frame", 28.0), ("456 px per frame", 456.0)];
const JUMPS_PER_LIST: f32 = 600.0;
const QUIET: Duration = Duration::from_millis(500);
const QUIET_POLL: Duration = Duration::from_millis(50);
const QUIET_LIMIT: Duration = Duration::from_secs(120);

pub(crate) fn emit(subject: &str, case: &str, metric: &str, value: f64) {
    let line = serde_json::json!({
        "subject": subject,
        "case": case,
        "metric": metric,
        "value": (value * 100.0).round() / 100.0,
    });
    println!("{line}");
}

pub(crate) fn ms(span: Duration) -> f64 {
    span.as_secs_f64() * 1e3
}

fn status_mib(key: &str) -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix(key).map(str::to_owned))
        })
        .and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

pub(crate) fn rss_mib() -> f64 {
    status_mib("VmRSS:")
}

async fn frame(window: AnyWindowHandle, cx: &mut AsyncApp, redraw: bool) {
    let (tx, rx) = async_channel::bounded(1);
    window
        .update(cx, |_, window, _| {
            if redraw {
                window.refresh();
            }
            window.on_next_frame(move |_, _| {
                tx.try_send(()).ok();
            });
        })
        .expect("the window is open");
    rx.recv().await.expect("a frame");
}

/// Asks for a redraw and waits until its frame starts.
pub(crate) async fn next_frame(window: AnyWindowHandle, cx: &mut AsyncApp) {
    frame(window, cx, true).await;
}

/// Waits until what is pending is drawn, leaving the window clean: a key dispatched into a dirty
/// window draws it first, and that draw would be timed with the key.
pub(crate) async fn drawn(window: AnyWindowHandle, cx: &mut AsyncApp) {
    frame(window, cx, false).await;
    frame(window, cx, false).await;
}

pub(crate) async fn frames(window: AnyWindowHandle, cx: &mut AsyncApp, count: usize) {
    for _ in 0..count {
        next_frame(window, cx).await;
    }
}

fn draw_snapshot(window: AnyWindowHandle, cx: &mut AsyncApp) -> Histogram<u64> {
    window
        .update(cx, |_, window, _| {
            window.frame_duration_snapshot().draw_duration_histogram
        })
        .expect("the window is open")
}

pub(crate) fn wheel(window: AnyWindowHandle, cx: &mut AsyncApp, dx: f32, dy: f32) {
    window
        .update(cx, |_, window, cx| {
            let event = ScrollEvent {
                position: point(px(WIDTH / 2.0), px(HEIGHT / 2.0)),
                delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
                ..ScrollEvent::default()
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
        })
        .expect("the window is open");
}

/// Dispatches one keystroke through the keymap and text input; returns how long it took.
pub(crate) fn key(window: AnyWindowHandle, cx: &mut AsyncApp, chord: &'static str) -> Duration {
    let keystroke = Keystroke::parse(chord)
        .expect("a keystroke")
        .with_simulated_ime();
    let begun = Instant::now();
    window
        .update(cx, |_, window, cx| window.dispatch_keystroke(keystroke, cx))
        .expect("the window is open");
    begun.elapsed()
}

/// `step` moves the view before each frame; prints the draw times of the measured frames.
pub(crate) async fn draws(
    subject: &str,
    case: &str,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    mut step: impl FnMut(&mut AsyncApp, usize),
) {
    let mut before = None;
    for frame in 0..WARMUP_FRAMES + MEASURED_FRAMES {
        if frame == WARMUP_FRAMES {
            before = Some(draw_snapshot(window, cx));
        }
        step(cx, frame);
        next_frame(window, cx).await;
    }
    let mut draws = draw_snapshot(window, cx);
    draws
        .subtract(before.expect("sampled after warm-up"))
        .expect("same histogram shape");
    let at = |q: f64| draws.value_at_quantile(q) as f64 / 1e6;
    emit(subject, case, "draw_p50_ms", at(0.5));
    emit(subject, case, "draw_p95_ms", at(0.95));
}

/// The four motions over a list of `content` pixels, by wheel.
pub(crate) async fn scroll_motions(
    subject: &str,
    prefix: &str,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    content: f32,
) {
    let jump = ("jump 1/600 of the list per frame", content / JUMPS_PER_LIST);
    for (name, step) in STEPS.into_iter().chain([jump, ("idle repaint", 0.0)]) {
        let case = format!("{prefix}{name}");
        draws(subject, &case, window, cx, |cx, _| {
            if step > 0.0 {
                wheel(window, cx, 0.0, step);
            }
        })
        .await;
        // Back to the top for the next case.
        wheel(window, cx, 0.0, -content);
    }
}

fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("/proc/self/stat");
    let (_, rest) = stat.rsplit_once(')').expect("a command name");
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let tick = |at: usize| fields[at].parse::<u64>().expect("a tick count");
    tick(11) + tick(12)
}

/// Waits until the process stops using the CPU, on any thread; returns when it stopped.
pub(crate) async fn settle(cx: &mut AsyncApp) -> Instant {
    let begun = Instant::now();
    let mut last = cpu_ticks();
    let mut quiet_since = None;
    loop {
        let polled = Instant::now();
        cx.background_executor().timer(QUIET_POLL).await;
        let now = cpu_ticks();
        // One 10 ms tick in a poll is a cursor blink, not work.
        if now - last <= 1 {
            let since = *quiet_since.get_or_insert(polled);
            if since.elapsed() >= QUIET {
                return since;
            }
        } else {
            quiet_since = None;
        }
        last = now;
        assert!(begun.elapsed() < QUIET_LIMIT, "the process never settled");
    }
}

/// The longest time the UI thread did not answer a 1 ms timer while this lived.
pub(crate) struct Heartbeat {
    worst: Rc<Cell<Duration>>,
    _beat: Task<()>,
}

impl Heartbeat {
    pub(crate) fn start(cx: &mut AsyncApp) -> Self {
        let worst = Rc::new(Cell::new(Duration::ZERO));
        let seen = worst.clone();
        let beat = cx.update(|cx| {
            cx.spawn(async move |cx| {
                let mut last = Instant::now();
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(1))
                        .await;
                    let now = Instant::now();
                    seen.set(seen.get().max(now - last));
                    last = now;
                }
            })
        });
        Self { worst, _beat: beat }
    }

    pub(crate) fn worst(&self) -> Duration {
        self.worst.get()
    }
}
