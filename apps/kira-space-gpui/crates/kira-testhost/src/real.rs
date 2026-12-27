//! `--window`: the app's own start on the real platform with a real backend, driven by the same
//! JSON lines. Input goes through the X server, so there is no virtual clock and no fake to tell
//! what to answer.

use std::cell::Cell;
use std::io::BufRead as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui::{AnyWindowHandle, App, AsyncApp, ClipboardItem, Window, WindowId, px, size};
use harness::keys;
use harness::xtest::{ALT_L, CONTROL_L, SHIFT_L, SUPER_L, Xtest};
use kira_app::desktop::{self, Desktop};
use kira_backend::Backend;
use kira_core::persisted::Persisted;
use kira_core::windows::Windows;
use kira_ui::mark::record;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::app::written;
use crate::protocol::{Button, Command, Error, ErrorKind, MouseKind, Phase, Reply};
use crate::tree;

/// How long the app gets to take an input in before the reply reads it.
const TAKE_IN: Duration = Duration::from_millis(30);
/// Real frames add to the mark record and nothing clears it: the app's windows hold no frame mark.
const FORGET: Duration = Duration::from_millis(50);
const TICK: Duration = Duration::from_millis(5);
/// Logical px one wheel detent stands for.
const DETENT: f32 = 40.0;

/// CPU time of the calling thread so far. A time that cannot be read ends the host: a zero would
/// pass every CPU limit.
fn thread_cpu() -> Duration {
    let ns = std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|stat| stat.split_whitespace().next()?.parse().ok());
    let Some(ns) = ns else {
        panic!("the thread's CPU time cannot be read from /proc/thread-self/schedstat");
    };
    Duration::from_nanos(ns)
}

/// The longest the main thread was unavailable to a ticking task (`worst`), and the most CPU it
/// used in one such stretch (`busy`), the harness's own reply apart.
struct Gap {
    since: Cell<(Instant, Duration)>,
    worst: Cell<Duration>,
    busy: Cell<Duration>,
}

impl Gap {
    fn new() -> Self {
        Self {
            since: Cell::new((Instant::now(), thread_cpu())),
            worst: Cell::default(),
            busy: Cell::default(),
        }
    }

    fn mark(&self) {
        let now = (Instant::now(), thread_cpu());
        let since = self.since.replace(now);
        self.worst.set(self.worst.get().max(now.0 - since.0));
        self.busy
            .set(self.busy.get().max(now.1.saturating_sub(since.1)));
    }

    /// Leaves `work` out: the app never draws it. Both run on the main thread, so `work` falls
    /// between two app tasks and never splits a stall of the app's.
    fn without<T>(&self, work: impl FnOnce() -> T) -> T {
        self.mark();
        let out = work();
        self.since.set((Instant::now(), thread_cpu()));
        out
    }

    fn take(&self) -> (Duration, Duration) {
        (
            self.worst.replace(Duration::ZERO),
            self.busy.replace(Duration::ZERO),
        )
    }
}

pub(crate) fn run(backend: PathBuf) -> ExitCode {
    let data_dir = desktop::data_dir([]);
    let desktop = match Desktop::launch(desktop::VERSION, Some(backend), &data_dir) {
        Ok(desktop) => desktop,
        Err(failure) => {
            eprintln!("kira-testhost: {}", failure.message);
            return ExitCode::from(failure.code);
        }
    };
    let x = match Xtest::connect() {
        Ok(x) => x,
        Err(error) => {
            eprintln!("kira-testhost: {error:#}");
            return ExitCode::FAILURE;
        }
    };
    let code = desktop.exit_code();
    let backend = desktop.backend();
    let exit = code.clone();
    desktop.application().run(move |cx| {
        desktop.boot(cx);
        // After the app's own quit handler, which wrote what waited and ended the backend: the
        // leak detector of the test features would panic on the stores still alive.
        cx.on_app_quit(move |_| end(exit.load(Ordering::SeqCst)))
            .detach();
        serve(Driver::new(x, backend), cx);
    });
    ExitCode::from(code.load(Ordering::SeqCst))
}

/// A future only by its type: the process ends here.
fn end(code: u8) -> std::future::Ready<()> {
    std::process::exit(code.into())
}

fn serve(mut driver: Driver, cx: &mut App) {
    let (lines, requests) = async_channel::unbounded::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if lines.send_blocking(line).is_err() {
                return;
            }
        }
    });
    let gap = driver.gap.clone();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            gap.mark();
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(FORGET).await;
            record::reset();
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(line) = requests.recv().await {
            let reply = driver.answer(&line, cx).await;
            if crate::write_reply(&reply).is_err() {
                break;
            }
        }
        // The driver is gone: the backend must not outlive the app.
        driver.backend.shutdown();
        cx.update(|cx| cx.quit());
    })
    .detach();
}

struct Driver {
    x: Xtest,
    backend: Arc<dyn Backend>,
    /// Every window seen, in the order first seen: its number is its place here.
    seen: Vec<WindowId>,
    /// The keys a mouse button is held down with.
    held: Vec<u8>,
    gap: Rc<Gap>,
}

struct Open {
    n: usize,
    handle: AnyWindowHandle,
    xid: u32,
}

fn xid(window: &Window) -> Option<u32> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        _ => None,
    }
}

fn failed(error: anyhow::Error) -> Error {
    Error::new(ErrorKind::Closed, format!("{error:#}"))
}

/// The X keysym of a GPUI key name.
fn keysym(key: &str) -> Result<u32> {
    Ok(match key {
        "enter" => 0xff0d,
        "escape" => 0xff1b,
        "tab" => 0xff09,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "space" => 0x20,
        other => {
            let function = other.strip_prefix('f').and_then(|n| n.parse::<u32>().ok());
            if let Some(n @ 1..=12) = function {
                return Ok(0xffbd + n);
            }
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                // Latin-1 keysyms are the code points.
                (Some(c), None) if u32::from(c) < 0x100 => u32::from(c),
                _ => anyhow::bail!("no key {other:?}"),
            }
        }
    })
}

impl Driver {
    fn new(x: Xtest, backend: Arc<dyn Backend>) -> Self {
        Self {
            x,
            backend,
            seen: Vec::new(),
            held: Vec::new(),
            gap: Rc::new(Gap::new()),
        }
    }

    fn windows(&mut self, cx: &mut App) -> Vec<Open> {
        let mut open: Vec<Open> = Vec::new();
        for handle in cx.windows() {
            let Ok(Some(xid)) = handle.update(cx, |_, window, _| xid(window)) else {
                continue;
            };
            let id = handle.window_id();
            let n = match self.seen.iter().position(|seen| *seen == id) {
                Some(n) => n,
                None => {
                    self.seen.push(id);
                    self.seen.len() - 1
                }
            };
            open.push(Open { n, handle, xid });
        }
        open.sort_by_key(|open| open.n);
        open
    }

    /// The window a request names; the active one, else the first, when it names none.
    fn target(&mut self, n: Option<usize>, cx: &mut App) -> Option<Open> {
        let mut windows = self.windows(cx);
        let at = match n {
            Some(n) => windows.iter().position(|open| open.n == n)?,
            None => {
                let active = windows.iter().position(|open| {
                    open.handle
                        .update(cx, |_, window, _| window.is_window_active())
                        .unwrap_or(false)
                });
                active.unwrap_or(0)
            }
        };
        (at < windows.len()).then(|| windows.swap_remove(at))
    }

    fn list(&mut self, cx: &mut App) -> Value {
        let windows = self.windows(cx);
        let list: Vec<Value> = windows
            .iter()
            .filter_map(|open| {
                let key = Windows::key_of(open.handle.window_id(), cx);
                let (active, view, scale) = open
                    .handle
                    .update(cx, |_, window, _| {
                        (
                            window.is_window_active(),
                            window.viewport_size(),
                            window.scale_factor(),
                        )
                    })
                    .ok()?;
                let (x, y) = self.x.origin(open.xid).ok()?;
                Some(json!({
                    "n": open.n,
                    "key": key,
                    "title": self.x.title(open.xid).unwrap_or_default(),
                    "active": active,
                    "minimized": self.x.hidden(open.xid).unwrap_or(false),
                    "bounds": {
                        "x": f32::from(x) / scale,
                        "y": f32::from(y) / scale,
                        "w": f32::from(view.width),
                        "h": f32::from(view.height),
                    },
                }))
            })
            .collect();
        list.into()
    }

    /// The screen point of `(x, y)` in a window.
    fn screen_point(&self, open: &Open, x: f32, y: f32, cx: &mut App) -> Result<(i16, i16)> {
        let scale = open
            .handle
            .update(cx, |_, window, _| window.scale_factor())?;
        let (left, top) = self.x.origin(open.xid)?;
        Ok((
            left + (x * scale).round() as i16,
            top + (y * scale).round() as i16,
        ))
    }

    /// The screen point of `(x, y)` in window `n`.
    fn screen_at(
        &mut self,
        n: Option<usize>,
        x: f32,
        y: f32,
        cx: &mut AsyncApp,
    ) -> Result<(i16, i16), Error> {
        let open = cx
            .update(|cx| self.target(n, cx))
            .ok_or_else(|| Error::new(ErrorKind::Closed, "no such window"))?;
        cx.update(|cx| self.screen_point(&open, x, y, cx))
            .map_err(failed)
    }

    /// Keys go to the active window: makes `open` it.
    async fn activate(&self, open: &Open, cx: &mut AsyncApp) -> Result<()> {
        let active = open
            .handle
            .update(cx, |_, window, _| window.is_window_active())?;
        if !active {
            open.handle
                .update(cx, |_, window, _| window.activate_window())?;
            cx.background_executor().timer(TAKE_IN * 3).await;
        }
        Ok(())
    }

    fn modifiers(&self, names: &[String]) -> Result<Vec<u8>> {
        names
            .iter()
            .map(|name| {
                let keysym = match name.as_str() {
                    "shift" => SHIFT_L,
                    "ctrl" | "secondary" => CONTROL_L,
                    "alt" => ALT_L,
                    "cmd" | "platform" => SUPER_L,
                    other => anyhow::bail!("no modifier {other:?}"),
                };
                Ok(self.x.keycode(keysym)?.0)
            })
            .collect()
    }

    fn hold(&self, codes: &[u8], down: bool) -> Result<()> {
        codes.iter().try_for_each(|code| self.x.key(*code, down))
    }

    fn stroke(&self, source: &str, phase: Option<Phase>) -> Result<()> {
        let stroke = keys::keystroke(source)?;
        let held = stroke.modifiers;
        let mut codes = Vec::new();
        for (on, keysym) in [
            (held.control, CONTROL_L),
            (held.alt, ALT_L),
            (held.platform, SUPER_L),
        ] {
            if on {
                codes.push(self.x.keycode(keysym)?.0);
            }
        }
        let (code, shifted) = self.x.keycode(keysym(&stroke.key)?)?;
        if held.shift || shifted {
            codes.push(self.x.keycode(SHIFT_L)?.0);
        }
        if !matches!(phase, Some(Phase::Up)) {
            self.hold(&codes, true)?;
            self.x.key(code, true)?;
        }
        if !matches!(phase, Some(Phase::Down)) {
            self.x.key(code, false)?;
            self.hold(&codes, false)?;
        }
        Ok(())
    }

    fn type_char(&self, character: char) -> Result<()> {
        let symbol = match character {
            '\n' => 0xff0d,
            '\t' => 0xff09,
            c if u32::from(c) < 0x100 => u32::from(c),
            c => anyhow::bail!("no key types {c:?}"),
        };
        let (code, shifted) = self.x.keycode(symbol)?;
        let shift = if shifted {
            vec![self.x.keycode(SHIFT_L)?.0]
        } else {
            Vec::new()
        };
        self.hold(&shift, true)?;
        self.x.key(code, true)?;
        self.x.key(code, false)?;
        self.hold(&shift, false)
    }

    async fn run(
        &mut self,
        command: Command,
        n: Option<usize>,
        cx: &mut AsyncApp,
    ) -> Result<Option<Value>, Error> {
        let target = |driver: &mut Self, cx: &mut AsyncApp| {
            cx.update(|cx| driver.target(n, cx))
                .ok_or_else(|| Error::new(ErrorKind::Closed, "no such window"))
        };
        match command {
            Command::Read {} => Ok(None),
            Command::Mouse {
                r#type,
                x,
                y,
                button,
                modifiers,
                ..
            } => {
                let (x, y) = self.screen_at(n, x, y, cx)?;
                let button = match button {
                    Button::Left => 1,
                    Button::Middle => 2,
                    Button::Right => 3,
                };
                (|| {
                    self.x.motion(x, y)?;
                    match r#type {
                        MouseKind::Move => Ok(()),
                        MouseKind::Down => {
                            self.held = self.modifiers(&modifiers)?;
                            self.hold(&self.held, true)?;
                            self.x.button(button, true)
                        }
                        MouseKind::Up => {
                            self.x.button(button, false)?;
                            let held = std::mem::take(&mut self.held);
                            self.hold(&held, false)
                        }
                    }
                })()
                .map_err(failed)?;
                Ok(None)
            }
            Command::Wheel {
                x,
                y,
                dx,
                dy,
                modifiers,
                ..
            } => {
                let (x, y) = self.screen_at(n, x, y, cx)?;
                (|| {
                    self.x.motion(x, y)?;
                    let held = self.modifiers(&modifiers)?;
                    self.hold(&held, true)?;
                    for (delta, back, forward) in [(dy, 4, 5), (dx, 6, 7)] {
                        let button = if delta < 0.0 { back } else { forward };
                        for _ in 0..(delta.abs() / DETENT).ceil() as usize {
                            self.x.button(button, true)?;
                            self.x.button(button, false)?;
                        }
                    }
                    self.hold(&held, false)
                })()
                .map_err(failed)?;
                Ok(None)
            }
            Command::Key { key, phase } => {
                let open = target(self, cx)?;
                self.activate(&open, cx).await.map_err(failed)?;
                let key = key.replace("secondary", "ctrl");
                self.stroke(&key, phase).map_err(failed)?;
                Ok(None)
            }
            Command::Text { text, .. } => {
                let open = target(self, cx)?;
                self.activate(&open, cx).await.map_err(failed)?;
                for character in text.chars() {
                    self.type_char(character).map_err(failed)?;
                    cx.background_executor().timer(TICK).await;
                }
                Ok(None)
            }
            Command::Resize { width, height } => {
                let open = target(self, cx)?;
                open.handle
                    .update(cx, |_, window, _| {
                        window.resize(size(px(width), px(height)))
                    })
                    .context("window gone")
                    .map_err(failed)?;
                Ok(None)
            }
            Command::CloseWindow {} => {
                let open = target(self, cx)?;
                self.x.close(open.xid).map_err(failed)?;
                Ok(None)
            }
            Command::Reopen {} => Ok(Some(json!({
                "raised": cx.update(kira_app::window::reopen)
            }))),
            Command::Clipboard { text } => Ok(cx.update(|cx| match text {
                Some(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    None
                }
                None => {
                    let text = cx.read_from_clipboard().and_then(|item| item.text());
                    Some(json!({ "text": text }))
                }
            })),
            Command::Call { method, args } => {
                let args = serde_json::to_value(args).map_err(|e| Error::bad(e.to_string()))?;
                match self.backend.call_raw(&method, args).await {
                    Ok(result) => Ok(Some(json!({ "ok": result }))),
                    Err(error) => Ok(Some(json!({ "failed": error.to_string() }))),
                }
            }
            Command::Stats {} => {
                let open = target(self, cx)?;
                let software = open
                    .handle
                    .update(cx, |_, window, _| window.gpu_specs())
                    .context("window gone")
                    .map_err(failed)?
                    .is_some_and(|gpu| gpu.is_software_emulated);
                let (gap, busy) = self.gap.take();
                let status = std::fs::read_to_string("/proc/self/status")
                    .map_err(|e| Error::bad(e.to_string()))?;
                let rss = status
                    .lines()
                    .find_map(|line| line.strip_prefix("VmRSS:"))
                    .and_then(|rest| rest.trim().trim_end_matches(" kB").parse::<u64>().ok());
                Ok(Some(json!({
                    "rssKb": rss,
                    "maxGapMs": gap.as_millis(),
                    "maxBusyMs": busy.as_millis(),
                    "softwareGpu": software,
                })))
            }
            Command::Storage {} => Ok(Some(
                cx.update(|cx| json!(written(&*cx.global::<Persisted>().0))),
            )),
            Command::Open(_)
            | Command::Close
            | Command::Screenshot { .. }
            | Command::Hit { .. }
            | Command::Focus { .. }
            | Command::Blur {}
            | Command::Activate { .. }
            | Command::Selection {}
            | Command::Cursor {}
            | Command::PseudoLocale {}
            | Command::HoldWork {}
            | Command::Answer { .. }
            | Command::Answers { .. }
            | Command::Emit { .. }
            | Command::Stream { .. }
            | Command::Clock { .. }
            | Command::Retention {}
            | Command::Draws {} => Err(Error::bad("not with --window")),
        }
    }

    /// The tree of a window as it is now.
    fn draw(&mut self, n: Option<usize>, cx: &mut App) -> Option<Box<RawValue>> {
        let open = self.target(n, cx)?;
        open.handle
            .update(cx, |_, window, app| {
                record::reset();
                window.refresh();
                window.draw(app).clear(app);
                tree::build(&record::tree(), window).map(|tree| tree.root)
            })
            .ok()?
            .ok()
    }

    async fn answer(&mut self, line: &str, cx: &mut AsyncApp) -> Reply {
        let mut reply = Reply::default();
        let request = match serde_json::from_str::<Value>(line) {
            Ok(request) => request,
            Err(error) => {
                reply.error = Some(Error::bad(format!("bad JSON: {error}")));
                return reply;
            }
        };
        reply.id = request["id"].clone();
        let n = request["window"].as_u64().map(|n| n as usize);
        let outcome = match serde_json::from_value::<Command>(request) {
            Ok(command) => {
                let settles = !matches!(command, Command::Read {} | Command::Stats {});
                let outcome = self.run(command, n, cx).await;
                if settles {
                    cx.background_executor().timer(TAKE_IN).await;
                }
                outcome
            }
            Err(error) => Err(Error::bad(error.to_string())),
        };
        match outcome {
            Ok(result) => reply.result = result,
            Err(error) => reply.error = Some(error),
        }
        let gap = self.gap.clone();
        cx.update(|cx| {
            gap.without(|| {
                reply.tree = self.draw(n, cx);
                reply.windows = Some(self.list(cx));
            });
        });
        reply
    }
}
