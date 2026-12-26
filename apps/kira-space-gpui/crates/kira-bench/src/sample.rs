//! Frame driving, draw times, UI-thread gaps, quiet detection, memory and the printed line.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};

use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseDownEvent, MouseUpEvent, PlatformInput, ScrollDelta,
    ScrollEvent, Task, point, px,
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
const IDLE: Duration = Duration::from_secs(10);
/// Linux's `USER_HZ`.
const TICKS_PER_SECOND: f64 = 100.0;

pub(crate) fn emit(subject: &str, case: &str, metric: &str, value: f64) {
    let line = serde_json::json!({
        "subject": subject,
        "case": case,
        "metric": metric,
        "value": (value * 100.0).round() / 100.0,
    });
    println!("{line}");
}

/// The executor's monotonic clock: real time on a real platform.
pub(crate) fn now(cx: &AsyncApp) -> Instant {
    cx.background_executor().now()
}

/// How long ago the kernel started this process, to the clock tick (10 ms).
pub(crate) fn process_age() -> Result<Duration> {
    let uptime = std::fs::read_to_string("/proc/uptime").context("/proc/uptime")?;
    let uptime: f64 = uptime
        .split_whitespace()
        .next()
        .context("an uptime")?
        .parse()?;
    let started = stat_field(19)? as f64 / TICKS_PER_SECOND;
    Ok(Duration::from_secs_f64((uptime - started).max(0.0)))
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

/// Bytes in live allocations and bytes freed but kept, over every glibc arena, in MiB.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn heap_mib() -> (f64, f64) {
    const MIB: f64 = 1024.0 * 1024.0;
    // SAFETY: takes nothing and only reads the allocator's own counters, under its locks.
    let info = unsafe { libc::mallinfo2() };
    (
        (info.uordblks + info.hblkhd) as f64 / MIB,
        info.fordblks as f64 / MIB,
    )
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn heap_mib() -> (f64, f64) {
    (f64::NAN, f64::NAN)
}

/// Hands freed heap back to the kernel, to tell what of the RSS it was.
pub(crate) fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: releases only free pages; live allocations are untouched.
    unsafe {
        libc::malloc_trim(0);
    }
}

pub(crate) fn footprint(subject: &str, case: &str) {
    let (used, free) = heap_mib();
    emit(subject, case, "rss_mib", rss_mib());
    emit(subject, case, "heap_used_mib", used);
    emit(subject, case, "heap_free_mib", free);
}

async fn frame(window: AnyWindowHandle, cx: &mut AsyncApp, redraw: bool) -> Result<()> {
    let (tx, rx) = async_channel::bounded(1);
    window.update(cx, |_, window, _| {
        if redraw {
            window.refresh();
        }
        window.on_next_frame(move |_, _| {
            tx.try_send(()).ok();
        });
    })?;
    rx.recv().await.context("a frame")
}

/// Asks for a redraw and waits until its frame starts.
pub(crate) async fn next_frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
    frame(window, cx, true).await
}

/// Counts the draws of a settled view nobody touches.
pub(crate) async fn idle(subject: &str, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
    settle(cx).await?;
    drawn(window, cx).await?;
    let before = draw_snapshot(window, cx)?.len();
    cx.background_executor().timer(IDLE).await;
    let drawn = draw_snapshot(window, cx)?.len() - before;
    emit(subject, "idle 10 s", "idle_draws", drawn as f64);
    Ok(())
}

/// Waits until what is pending is drawn, leaving the window clean: a key dispatched into a dirty
/// window draws it first, and that draw would be timed with the key.
pub(crate) async fn drawn(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
    frame(window, cx, false).await?;
    frame(window, cx, false).await
}

pub(crate) async fn frames(window: AnyWindowHandle, cx: &mut AsyncApp, count: usize) -> Result<()> {
    for _ in 0..count {
        next_frame(window, cx).await?;
    }
    Ok(())
}

fn draw_snapshot(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Histogram<u64>> {
    window.update(cx, |_, window, _| {
        window.frame_duration_snapshot().draw_duration_histogram
    })
}

pub(crate) fn wheel(window: AnyWindowHandle, cx: &mut AsyncApp, dx: f32, dy: f32) -> Result<()> {
    window.update(cx, |_, window, cx| {
        let event = ScrollEvent {
            position: point(px(WIDTH / 2.0), px(HEIGHT / 2.0)),
            delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
            ..ScrollEvent::default()
        };
        window.dispatch_event(PlatformInput::Scroll(event), cx);
    })
}

/// Dispatches one keystroke through the keymap and text input; returns how long it took.
pub(crate) fn key(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    chord: &'static str,
) -> Result<Duration> {
    let keystroke = Keystroke::parse(chord)
        .context("a keystroke")?
        .with_simulated_ime();
    let begun = now(cx);
    window.update(cx, |_, window, cx| window.dispatch_keystroke(keystroke, cx))?;
    Ok(begun.elapsed())
}

pub(crate) fn click(window: AnyWindowHandle, cx: &mut AsyncApp, x: f32, y: f32) -> Result<()> {
    let position = point(px(x), px(y));
    window.update(cx, |_, window, cx| {
        let down = MouseDownEvent {
            position,
            click_count: 1,
            ..MouseDownEvent::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        let up = MouseUpEvent {
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    })
}

/// `step` moves the view before each frame; prints the draw times of the measured frames.
pub(crate) async fn draws(
    subject: &str,
    case: &str,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    mut step: impl FnMut(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    let mut before = None;
    for frame in 0..WARMUP_FRAMES + MEASURED_FRAMES {
        if frame == WARMUP_FRAMES {
            before = Some(draw_snapshot(window, cx)?);
        }
        step(cx, frame)?;
        next_frame(window, cx).await?;
    }
    let mut draws = draw_snapshot(window, cx)?;
    draws
        .subtract(before.context("sampled after warm-up")?)
        .context("same histogram shape")?;
    let at = |q: f64| draws.value_at_quantile(q) as f64 / 1e6;
    emit(subject, case, "draw_p50_ms", at(0.5));
    emit(subject, case, "draw_p95_ms", at(0.95));
    Ok(())
}

/// The four motions over a list of `content` pixels, by wheel.
pub(crate) async fn scroll_motions(
    subject: &str,
    prefix: &str,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    content: f32,
) -> Result<()> {
    let jump = ("jump 1/600 of the list per frame", content / JUMPS_PER_LIST);
    for (name, step) in STEPS.into_iter().chain([jump, ("idle repaint", 0.0)]) {
        let case = format!("{prefix}{name}");
        draws(subject, &case, window, cx, |cx, _| {
            if step > 0.0 {
                wheel(window, cx, 0.0, step)?;
            }
            Ok(())
        })
        .await?;
        // Back to the top for the next case.
        wheel(window, cx, 0.0, -content)?;
    }
    Ok(())
}

/// Field `at` of `/proc/self/stat`, counted from the one after the command name.
fn stat_field(at: usize) -> Result<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").context("/proc/self/stat")?;
    let (_, rest) = stat.rsplit_once(')').context("a command name")?;
    let field = rest.split_whitespace().nth(at).context("a stat field")?;
    Ok(field.parse()?)
}

fn cpu_ticks() -> Result<u64> {
    Ok(stat_field(11)? + stat_field(12)?)
}

/// Waits until the process stops using the CPU, on any thread; returns when it stopped.
pub(crate) async fn settle(cx: &mut AsyncApp) -> Result<Instant> {
    let begun = now(cx);
    let mut last = cpu_ticks()?;
    let mut quiet_since = None;
    loop {
        let polled = now(cx);
        cx.background_executor().timer(QUIET_POLL).await;
        let ticks = cpu_ticks()?;
        // One 10 ms tick in a poll is a cursor blink, not work.
        if ticks - last <= 1 {
            let since = *quiet_since.get_or_insert(polled);
            if since.elapsed() >= QUIET {
                return Ok(since);
            }
        } else {
            quiet_since = None;
        }
        last = ticks;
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
                let mut last = now(cx);
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(1))
                        .await;
                    let beat = now(cx);
                    seen.set(seen.get().max(beat - last));
                    last = beat;
                }
            })
        });
        Self { worst, _beat: beat }
    }

    pub(crate) fn worst(&self) -> Duration {
        self.worst.get()
    }
}
