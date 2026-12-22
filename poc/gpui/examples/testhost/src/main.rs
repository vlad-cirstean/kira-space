//! In-process host: an example's view in a test window with the production text system, driven by
//! the harness hook's JSON lines on stdin. Nothing is shown and no display is needed.
//!
//! `testhost <view> [view args]` serves the hook. `testhost --shot <png> <view> [view args]` renders
//! one picture with the headless GPU renderer and exits.
//!
//! On top of the hook: `resize` goes through the test window's resize callback, and
//! `{"cmd":"advance_clock","ms":n}` fires timers, which never run on their own here.

use std::cell::RefCell;
use std::io::{BufRead as _, Write as _};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, HeadlessAppContext, PlatformTextSystem, Size,
    TestAppContext, TestDispatcher, Window, px, size,
};
use gpui_component::Root;
use harness::hook;
use serde_json::{Value, json};

/// Frames one command may take before it counts as an endless animation.
const MAX_FRAMES: usize = 120;

fn usage() -> ! {
    eprintln!("usage: testhost [--shot FILE] grid [grid args]");
    std::process::exit(2)
}

fn text_system() -> Arc<dyn PlatformTextSystem> {
    #[cfg(target_os = "linux")]
    {
        // The same call as the Linux platform's, so glyph widths are the window's.
        Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("IBM Plex Sans"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        gpui_platform::current_platform(true).text_system()
    }
}

fn window_size() -> Size<gpui::Pixels> {
    let (width, height) = harness::window_size();
    size(px(width), px(height))
}

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyView>;

fn view(name: &str, args: Vec<String>) -> Build {
    match name {
        "grid" => {
            let args = grid::parse_args(args);
            Box::new(move |window, cx| grid::build(args, window, cx).into())
        }
        _ => usage(),
    }
}

/// Runs foreground tasks and next-frame callbacks until neither is left.
fn run_frames<C>(
    cx: &mut C,
    park: impl Fn(&C),
    frame: impl Fn(&mut C) -> usize,
    what: &str,
) -> Result<(), String> {
    for _ in 0..MAX_FRAMES {
        park(cx);
        if frame(cx) == 0 {
            return Ok(());
        }
    }
    Err(format!("still animating after {MAX_FRAMES} frames: {what}"))
}

/// Runs the pending next-frame callbacks of every window, as a platform frame would.
fn next_frame(app: &mut App) -> usize {
    app.windows()
        .into_iter()
        .map(|w| {
            w.update(app, |_, window, app| window.simulate_next_frame(app))
                .unwrap_or(0)
        })
        .sum()
}

/// Reduced motion, because widget animations read the wall clock, not the test clock: how many
/// frames one takes would depend on the machine.
fn init(cx: &mut App) {
    harness::init(cx);
    cx.set_reduce_motion(true);
}

struct Host {
    cx: TestAppContext,
    window: AnyWindowHandle,
}

impl Host {
    fn open(build: Build) -> Result<Self, String> {
        let mut cx =
            TestAppContext::build_with_text_system(TestDispatcher::new(0), None, text_system());
        cx.update(init);
        let window = cx.open_window(window_size(), |window, cx| {
            let view = build(window, cx);
            Root::new(view, window, cx)
        });
        let mut host = Self {
            cx,
            window: window.into(),
        };
        host.settle("start")?;
        Ok(host)
    }

    fn settle(&mut self, what: &str) -> Result<(), String> {
        run_frames(
            &mut self.cx,
            |cx| cx.run_until_parked(),
            |cx| cx.update(next_frame),
            what,
        )
    }

    fn command(&mut self, request: Value) -> Result<Value, String> {
        let what = request.to_string();
        match request["cmd"].as_str() {
            Some("resize") => {
                if request["window"].as_u64().unwrap_or(0) != 0 {
                    return Err("resize reaches window 0 only".into());
                }
                let side = |key: &str| {
                    request[key]
                        .as_f64()
                        .map(|v| px(v as f32))
                        .ok_or_else(|| format!("{key} must be a number"))
                };
                let to = size(side("width")?, side("height")?);
                self.cx.simulate_window_resize(self.window, to);
                self.settle(&what)?;
                Ok(Value::Null)
            }
            Some("advance_clock") => {
                let ms = request["ms"].as_u64().ok_or("ms must be a whole number")?;
                self.cx.executor().advance_clock(Duration::from_millis(ms));
                self.settle(&what)?;
                Ok(Value::Null)
            }
            _ => self.hook(request, &what),
        }
    }

    fn hook(&mut self, request: Value, what: &str) -> Result<Value, String> {
        let outcome = Rc::new(RefCell::new(None));
        let slot = outcome.clone();
        let window = self.window;
        self.cx.update(|app| {
            app.spawn(async move |cx| {
                let result = hook::command(window, cx, &request).await;
                slot.replace(Some(result));
            })
            .detach();
        });
        self.settle(what)?;
        outcome
            .take()
            .unwrap_or_else(|| Err(format!("command stalled: {what}")))
    }

    fn serve(mut self) {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let (id, outcome) = match serde_json::from_str::<Value>(&line) {
                Ok(request) => (request["id"].clone(), self.command(request)),
                Err(e) => (Value::Null, Err(format!("bad JSON: {e}"))),
            };
            let answer = match &outcome {
                Ok(result) => json!({ "id": id, "result": result }),
                Err(message) => json!({ "id": id, "error": message }),
            };
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{answer}");
            let _ = out.flush();
            if outcome.as_ref().is_ok_and(|v| v == "quit") {
                break;
            }
        }
    }
}

fn shot(path: &str, build: Build) -> anyhow::Result<()> {
    let mut cx = HeadlessAppContext::with_platform(
        text_system(),
        Arc::new(gpui_kit_assets::Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(init);
    let window: AnyWindowHandle = cx
        .open_window(window_size(), |window, cx| {
            let view = build(window, cx);
            cx.new(|cx| Root::new(view, window, cx))
        })?
        .into();
    // Two rounds: a scroll or an editor asked for while building lands on a later frame.
    for _ in 0..2 {
        cx.update_window(window, |_, window, _| window.refresh())?;
        run_frames(
            &mut cx,
            |cx| cx.run_until_parked(),
            |cx| cx.update(next_frame),
            "shot",
        )
        .map_err(anyhow::Error::msg)?;
    }
    cx.capture_screenshot(window)?.save(path)?;
    Ok(())
}

fn main() {
    let mut argv = std::env::args().skip(1);
    let Some(first) = argv.next() else { usage() };
    if first == "--shot" {
        let (Some(path), Some(name)) = (argv.next(), argv.next()) else {
            usage()
        };
        if let Err(err) = shot(&path, view(&name, argv.collect())) {
            eprintln!("testhost: {err:#}");
            std::process::exit(1);
        }
        return;
    }
    match Host::open(view(&first, argv.collect())) {
        Ok(host) => host.serve(),
        Err(message) => {
            eprintln!("testhost: {message}");
            std::process::exit(1);
        }
    }
}
