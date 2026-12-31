//! One app context: a view in a test window, its fake backend and what it has told the driver.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, LeakDetectorSnapshot, Modifiers, ModifiersChangedEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    PlatformTextSystem, Point, Render, ScrollDelta, ScrollEvent, TouchPhase, Window, div, point,
    px, size,
};
use gpui_base::TextSelection;
use harness::keys;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use kira_backend::fake::{Fake, FakeStream};
use kira_backend::message::{Event, StreamName, WireError};
use kira_core::clock::Clock;
use kira_core::persisted::{MemoryStorage, Persisted, Storage};
use kira_i18n::format::Locale;
use kira_ui::mark::record;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::cx::Cx;
use crate::faults;
use crate::protocol::{
    Answered, Button, Call, Command, Error, ErrorKind, MouseKind, Open, Phase, Reply, StreamEvent,
};
use crate::shaped::{self, Recording, Shaped};
use crate::tree::{self, Target};
use crate::views::{self, Env};

/// Frames one command may take before it counts as an endless animation.
const MAX_FRAMES: usize = 120;
/// The library's default caret blink phase.
const CURSOR_BLINK: Duration = Duration::from_millis(500);

struct Framed(Option<AnyView>);

impl Render for Framed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.0 {
            Some(view) => record::frame(view.clone()),
            None => record::frame(div()),
        }
    }
}

fn platform_text_system() -> Arc<dyn PlatformTextSystem> {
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

/// The handles `check`, a panicking leak assertion, names; none when it passes.
fn leaked(check: impl FnOnce()) -> Vec<String> {
    let Err(panic) = catch_unwind(AssertUnwindSafe(check)) else {
        return Vec::new();
    };
    let message = panic
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| "leak check failed".into());
    message
        .lines()
        .filter(|line| line.starts_with("Leaked handle"))
        .map(str::to_owned)
        .collect()
}

fn modifiers(names: &[String]) -> Result<Modifiers, Error> {
    let mut all = Modifiers::default();
    for name in names {
        match name.as_str() {
            "shift" => all.shift = true,
            "ctrl" => all.control = true,
            "alt" => all.alt = true,
            "cmd" => all.platform = true,
            _ => return Err(Error::bad(format!("unknown modifier {name}"))),
        }
    }
    Ok(all)
}

/// `secondary` is the platform's shortcut modifier, as in the driver's chords.
fn secondary(key: &str) -> String {
    let platform = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    key.split('-')
        .map(|part| if part == "secondary" { platform } else { part })
        .collect::<Vec<_>>()
        .join("-")
}

/// The driver keeps local storage as text: each value is JSON, or a bare string.
fn stored(entries: &BTreeMap<String, String>) -> BTreeMap<String, Value> {
    entries
        .iter()
        .map(|(key, text)| {
            let value = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.clone()));
            (key.clone(), value)
        })
        .collect()
}

pub(crate) fn written(storage: &dyn Storage) -> BTreeMap<String, String> {
    storage
        .entries()
        .into_iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(text) => text,
                other => other.to_string(),
            };
            (key, text)
        })
        .collect()
}

struct LiveStream {
    id: u64,
    stream: FakeStream,
}

pub(crate) struct ViewContext {
    cx: Cx,
    window: AnyWindowHandle,
    fake: Arc<Fake>,
    /// What the app wrote: `close` returns it and the next `open` starts from it.
    storage: Rc<MemoryStorage>,
    /// The mouse button held down.
    pressed: Option<MouseButton>,
    /// The keys down and not yet up, so a second down of one repeats it.
    keys_down: BTreeSet<String>,
    before_view: LeakDetectorSnapshot,
    /// The whole app, whose stores live in globals.
    whole_app: bool,
    streams: Vec<LiveStream>,
    next_stream: u64,
    shaped: shaped::Log,
    targets: Vec<Target>,
    sent: Option<Box<RawValue>>,
    /// The empty window that is active while the app's is not.
    away: Option<AnyWindowHandle>,
}

impl ViewContext {
    /// `view` is `None` for the blank view.
    pub(crate) fn open(open: Open, blank: bool) -> Result<Self, Error> {
        if !blank && !views::is_built(&open.view) {
            return Err(Error::new(
                ErrorKind::NotBuilt,
                format!("not built: {}", open.view),
            ));
        }
        record::reset();
        let shaped = shaped::Log::default();
        let text_system = Arc::new(Recording::new(platform_text_system(), shaped.clone()));
        let mut cx = Cx::new(text_system, open.pixels)?;
        let fake = Fake::new();
        fake.answer_later();
        let storage = Rc::new(MemoryStorage::new(stored(&open.storage)));
        let start = open
            .now
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
            .unwrap_or(Timestamp::UNIX_EPOCH);
        let zone = match &open.timezone {
            Some(name) => TimeZone::get(name).map_err(|e| Error::bad(e.to_string()))?,
            None => TimeZone::UTC,
        };
        let locale = open
            .locale
            .as_deref()
            .unwrap_or("en-US")
            .parse::<Locale>()
            .map_err(|e| Error::bad(e.to_string()))?;
        if open.mac {
            cx.report_mac()?;
        }
        let env = Env {
            backend: fake.clone(),
            window_key: open.window_key.clone().unwrap_or_default(),
        };
        let before_view = cx.update(|app| {
            if let Err(error) = app.text_system().add_fonts(kira_ui::fonts::all()) {
                log::error!("fonts: {error:#}");
            }
            harness::init(app);
            // Over the harness theme.
            kira_ui::theme::apply(app);
            // Widget animations read the wall clock, not the test clock: how many frames one
            // takes would depend on the machine.
            app.set_reduce_motion(true);
            kira_ui::icon::hold_spinners(app);
            app.set_global(env);
            // The clock and the saved values are the driver's: the app reads neither system time
            // nor a file.
            Clock::install(start, zone, locale, app);
            app.set_global(Persisted(storage.clone()));
            app.leak_detector_snapshot()
        });
        let name = open.view.clone();
        let whole_app = !blank && views::is_window(&name);
        let window = cx.open_window(size(px(open.width), px(open.height)), |window, cx| {
            let view = (!blank).then(|| views::build(&name, window, cx)).flatten();
            let framed = cx.new(|_| Framed(view));
            kira_ui::theme::window_root(framed, window, cx)
        })?;
        // A real window is the active one; chords and app menus look for it.
        cx.update(|app| app.update_window(window, |_, window, _| window.activate_window()))
            .map_err(|e| Error::bad(e.to_string()))?;
        Ok(Self {
            cx,
            window,
            fake,
            storage,
            pressed: None,
            keys_down: BTreeSet::new(),
            before_view,
            whole_app,
            streams: Vec::new(),
            next_stream: 1,
            shaped,
            targets: Vec::new(),
            sent: None,
            away: None,
        })
    }

    /// Runs tasks and next-frame callbacks until neither is left. The test platform draws a window
    /// marked dirty, as a real one does: a change nothing announced stays undrawn here too.
    pub(crate) fn settle(&mut self) -> Result<(), Error> {
        for _ in 0..MAX_FRAMES {
            self.cx.run_until_parked();
            if self.cx.update(next_frame) == 0 {
                return Ok(());
            }
        }
        Err(Error::new(
            ErrorKind::Animating,
            format!("still animating after {MAX_FRAMES} frames"),
        ))
    }

    fn with_window<R>(&mut self, run: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R, Error> {
        let window = self.window;
        self.cx
            .update(|app| window.update(app, |_, window, app| run(window, app)))
            .map_err(|error| Error::new(ErrorKind::Closed, format!("window gone: {error:#}")))
    }

    /// The test platform only moves activation from one window to another.
    fn activate(&mut self, active: bool) -> Result<(), Error> {
        if !active && self.away.is_none() {
            let size = size(px(1.0), px(1.0));
            self.away = Some(self.cx.open_window(size, |_, _| gpui::Empty)?);
        }
        let target = match (active, self.away) {
            (false, Some(away)) => away,
            _ => self.window,
        };
        self.cx
            .update(|app| app.update_window(target, |_, window, _| window.activate_window()))
            .map_err(|error| Error::new(ErrorKind::Closed, format!("window gone: {error:#}")))?;
        self.cx.run_until_parked();
        if active {
            self.close_away();
        }
        Ok(())
    }

    fn close_away(&mut self) {
        if let Some(away) = self.away.take() {
            self.cx.update(|app| {
                away.update(app, |_, window, _| window.remove_window()).ok();
            });
            self.cx.run_until_parked();
        }
    }

    fn send(&mut self, event: PlatformInput) -> Result<(), Error> {
        self.with_window(|window, app| {
            window.dispatch_event(event, app);
        })
    }

    /// Down and up: GPUI clicks a focused element when `enter` or `space` is released. A `phase`
    /// sends one half.
    fn press(&mut self, keystroke: Keystroke, phase: Option<Phase>) -> Result<bool, Error> {
        let is_held = match phase {
            Some(Phase::Down) => !self.keys_down.insert(keystroke.key.clone()),
            Some(Phase::Up) => {
                self.keys_down.remove(&keystroke.key);
                false
            }
            None => false,
        };
        self.with_window(|window, app| {
            // A real keyboard reports its modifiers going down and up around the key.
            let held = keystroke.modifiers;
            let changed = |modifiers| {
                PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                    modifiers,
                    capslock: Default::default(),
                })
            };
            if held.modified() && !is_held && !matches!(phase, Some(Phase::Up)) {
                window.dispatch_event(changed(held), app);
            }
            let release = KeyUpEvent {
                keystroke: keystroke.clone(),
            };
            let handled = match phase {
                Some(Phase::Up) => false,
                // A repeat types no text: only the key event says it is held.
                _ if is_held => {
                    let repeat = KeyDownEvent {
                        keystroke,
                        is_held,
                        prefer_character_input: false,
                    };
                    !window
                        .dispatch_event(PlatformInput::KeyDown(repeat), app)
                        .propagate
                }
                _ => window.dispatch_keystroke(keystroke, app),
            };
            if !matches!(phase, Some(Phase::Down)) {
                window.dispatch_event(PlatformInput::KeyUp(release), app);
                if held.modified() {
                    window.dispatch_event(changed(Modifiers::default()), app);
                }
            }
            handled
        })
    }

    /// Any command but `open` and `close`.
    pub(crate) fn run(&mut self, command: Command) -> Result<Option<Value>, Error> {
        match command {
            Command::Mouse {
                r#type,
                x,
                y,
                button,
                clicks,
                modifiers: held,
                hold_focus,
            } => self.mouse(
                r#type,
                point(px(x), px(y)),
                button,
                clicks,
                modifiers(&held)?,
                hold_focus,
            ),
            Command::Wheel {
                x,
                y,
                dx,
                dy,
                modifiers: held,
                phase,
            } => {
                let touch_phase = match phase.as_deref() {
                    None => TouchPhase::Moved,
                    Some("started") => TouchPhase::Started,
                    Some(other) => return Err(Error::bad(format!("unknown wheel phase: {other}"))),
                };
                let event = ScrollEvent {
                    position: point(px(x), px(y)),
                    // DOM deltas point the other way.
                    delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
                    modifiers: modifiers(&held)?,
                    touch_phase,
                    ..ScrollEvent::default()
                };
                self.send(PlatformInput::Scroll(event))?;
                Ok(None)
            }
            Command::Hit { node, x, y } => self.hit(node, point(px(x), px(y))),
            Command::Key { key, phase } => {
                let stroke = keys::keystroke(&secondary(&key))
                    .map_err(|error| Error::bad(format!("{error:#}")))?;
                let handled = self.press(stroke, phase)?;
                Ok(Some(json!({ "handled": handled })))
            }
            Command::Text { text, whole: true } => {
                let stroke = Keystroke {
                    modifiers: Modifiers::default(),
                    key: String::new(),
                    key_char: Some(text),
                };
                self.press(stroke, None)?;
                self.settle()?;
                Ok(None)
            }
            Command::Text { text, .. } => {
                let steps = keys::text(&text).map_err(|error| Error::bad(format!("{error:#}")))?;
                for (_, stroke) in steps {
                    self.press(stroke, None)?;
                    self.settle()?;
                }
                Ok(None)
            }
            Command::Resize { width, height } => {
                self.cx.resize(self.window, size(px(width), px(height)));
                Ok(None)
            }
            Command::Answer {
                call,
                result,
                error,
                delay_ms,
            } => Ok(self.answer(call, error.map_or(Ok(result), Err), delay_ms)),
            Command::Answers { answers } => self.answers(answers),
            Command::Emit {
                channel,
                payload,
                window,
                focused,
            } => {
                self.fake.emit(Event {
                    channel,
                    window,
                    focused,
                    payload,
                });
                Ok(None)
            }
            Command::Stream {
                stream,
                data,
                close,
            } => self.stream(stream, data.as_deref(), close),
            Command::Clock { advance, next } => self.clock(advance, next),
            Command::Clipboard { text } => Ok(match text {
                Some(text) => {
                    self.cx
                        .update(|app| app.write_to_clipboard(ClipboardItem::new_string(text)));
                    None
                }
                None => {
                    let text = self
                        .cx
                        .update(|app| app.read_from_clipboard())
                        .and_then(|item| item.text());
                    Some(json!({ "text": text }))
                }
            }),
            Command::Screenshot { path } => self.screenshot(&path),
            Command::Storage {} => Ok(Some(json!(written(&*self.storage)))),
            Command::Focus { node } => self.focus(node),
            Command::Selection {} => {
                let text = self.with_window(TextSelection::selected_text)?;
                Ok(Some(json!({ "text": text })))
            }
            Command::Cursor {} => Ok(Some(json!({ "cursor": self.cursor()? }))),
            Command::Blur {} => {
                self.with_window(|window, cx| window.blur(cx))?;
                self.settle()?;
                Ok(None)
            }
            Command::Activate { active } => {
                self.activate(active)?;
                self.settle()?;
                Ok(None)
            }
            Command::HoldWork {} => {
                self.cx.update(kira_core::background::hold);
                Ok(None)
            }
            Command::PseudoLocale {} => {
                self.cx.update(|cx| {
                    let locale = Clock::locale(cx).clone();
                    kira_core::text::set_pseudo(locale, cx);
                });
                Ok(None)
            }
            Command::Retention {} => self.retention(),
            Command::Draws {} => {
                let draws = self.with_window(|window, _| {
                    window
                        .frame_duration_snapshot()
                        .draw_duration_histogram
                        .len()
                })?;
                Ok(Some(json!({ "draws": draws })))
            }
            Command::Open(_) | Command::Close => Err(Error::bad("handled by the caller")),
            Command::Read {}
            | Command::CloseWindow {}
            | Command::Reopen {}
            | Command::Call { .. }
            | Command::Stats {} => Err(Error::bad("only with --window")),
        }
    }

    fn mouse(
        &mut self,
        kind: MouseKind,
        position: Point<Pixels>,
        button: Button,
        clicks: Option<usize>,
        modifiers: Modifiers,
        hold_focus: bool,
    ) -> Result<Option<Value>, Error> {
        let button = match button {
            Button::Left => MouseButton::Left,
            Button::Right => MouseButton::Right,
            Button::Middle => MouseButton::Middle,
        };
        let click_count = clicks.unwrap_or(1);
        let event = match kind {
            MouseKind::Move => PlatformInput::MouseMove(MouseMoveEvent {
                position,
                modifiers,
                pressed_button: self.pressed,
            }),
            MouseKind::Down => {
                self.pressed = Some(button);
                PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                })
            }
            MouseKind::Up => {
                self.pressed = None;
                PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                })
            }
        };
        if hold_focus {
            // Given back before the next frame, so nothing sees it leave.
            self.with_window(|window, app| {
                let held = window.focused(app);
                window.dispatch_event(event, app);
                if let Some(held) = held {
                    window.focus(&held, app);
                }
            })?;
        } else {
            self.send(event)?;
        }
        Ok(None)
    }

    fn hit(&mut self, node: usize, at: Point<Pixels>) -> Result<Option<Value>, Error> {
        let targets = std::mem::take(&mut self.targets);
        let outcome = self.with_window(|window, _| {
            let under = |target: &Target| match target {
                Target::Marked(hitbox, _) => hitbox.is_hovered_at(at, window),
                Target::Root => true,
            };
            let hit = targets.get(node).map(under);
            (hit, targets.iter().rposition(under))
        });
        self.targets = targets;
        let (hit, top) = outcome?;
        let hit = hit.ok_or_else(|| Error::bad(format!("no node {node}")))?;
        Ok(Some(json!({ "hit": hit, "top": top })))
    }

    /// Gives a mark the keyboard focus, when it tracks a handle of its own.
    fn focus(&mut self, node: usize) -> Result<Option<Value>, Error> {
        let handle = match self.targets.get(node) {
            Some(Target::Marked(_, handle)) => handle.clone(),
            Some(_) => None,
            None => return Err(Error::bad(format!("no node {node}"))),
        };
        let focused = handle.is_some();
        if let Some(handle) = handle {
            self.with_window(|window, cx| window.focus(&handle, cx))?;
            self.settle()?;
        }
        Ok(Some(json!({ "focused": focused })))
    }

    fn answer(
        &mut self,
        call: u64,
        result: Result<Value, WireError>,
        delay_ms: Option<u64>,
    ) -> Option<Value> {
        if !self.fake.open_calls().contains(&call) {
            return Some(json!({ "cancelled": true }));
        }
        let fake = self.fake.clone();
        match delay_ms {
            None => {
                fake.answer(call, result);
            }
            Some(ms) => self.cx.update(|app| {
                let timer = app.background_executor().timer(Duration::from_millis(ms));
                app.spawn(async move |_| {
                    timer.await;
                    fake.answer(call, result);
                })
                .detach();
            }),
        }
        None
    }

    /// An answer can cancel a later one's call, so each is taken after the app parked. The batch is
    /// drawn once, after the last, as answers that arrive within one frame are.
    fn answers(&mut self, answers: Vec<Answered>) -> Result<Option<Value>, Error> {
        let mut cancelled = Vec::new();
        let mut slowest = Duration::ZERO;
        let mut last = Duration::ZERO;
        for Answered {
            call,
            result,
            error,
        } in answers
        {
            let began = Instant::now();
            if self
                .answer(call, error.map_or(Ok(result), Err), None)
                .is_some()
            {
                cancelled.push(call);
            }
            self.cx.park();
            last = began.elapsed();
            slowest = slowest.max(last);
        }
        let began = Instant::now();
        self.settle()?;
        // The frame holds the last answer's tasks and the draw.
        slowest = slowest.max(last + began.elapsed());
        let slowest_ms = slowest.as_secs_f64() * 1e3;
        Ok(Some(
            json!({ "cancelled": cancelled, "slowestMs": slowest_ms }),
        ))
    }

    fn stream(&mut self, id: u64, data: Option<&str>, close: bool) -> Result<Option<Value>, Error> {
        let at = self
            .streams
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| Error::bad(format!("no stream {id}")))?;
        if let Some(data) = data {
            let bytes = STANDARD
                .decode(data)
                .map_err(|error| Error::bad(format!("data: {error}")))?;
            self.streams[at]
                .stream
                .send(bytes)
                .map_err(|error| Error::bad(format!("stream {id}: {error}")))?;
        }
        if close {
            self.streams.remove(at);
        }
        Ok(None)
    }

    fn cursor(&mut self) -> Result<String, Error> {
        let id = self.window.window_id().as_u64();
        let state = self.cx.update(|app| app.debug_state());
        let style = state["windows"]
            .as_array()
            .and_then(|all| all.iter().find(|w| w["id"].as_u64() == Some(id)))
            .map(|w| w["cursor_style"].clone())
            .ok_or_else(|| Error::bad("no window state"))?;
        Ok(match style.as_str() {
            // No element under the mouse asks for one.
            None | Some("Arrow") => "default".to_owned(),
            Some("PointingHand") => "pointer".to_owned(),
            Some("IBeam") => "text".to_owned(),
            Some(other) => other.to_owned(),
        })
    }

    /// Writes a PNG of the whole window, at the window's scale.
    fn screenshot(&mut self, path: &str) -> Result<Option<Value>, Error> {
        let picture = self
            .with_window(|window, _| window.render_to_image())?
            .map_err(|error| Error::bad(format!("no picture: {error:#}")))?;
        picture
            .save(path)
            .map_err(|error| Error::bad(format!("{path}: {error}")))?;
        Ok(Some(
            json!({ "width": picture.width(), "height": picture.height() }),
        ))
    }

    fn clock(&mut self, advance: Option<u64>, next: bool) -> Result<Option<Value>, Error> {
        if let Some(ms) = advance {
            self.cx.executor().advance_clock(Duration::from_millis(ms));
            return Ok(None);
        }
        if !next {
            return Err(Error::bad("clock takes advance or next"));
        }
        let before = self.cx.executor().now();
        if !self.cx.advance_to_next_timer() {
            return Ok(Some(Value::Null));
        }
        self.cx.executor().advance_clock(Duration::ZERO);
        self.settle()?;
        let advanced = self.cx.executor().now().saturating_duration_since(before);
        Ok(Some(json!({ "advanced": advanced.as_millis() })))
    }

    /// Calls, streams, the tree and unrecorded text since the last reply.
    pub(crate) fn report(&mut self, reply: &mut Reply) -> Result<(), Error> {
        reply.calls = self
            .fake
            .take_calls()
            .into_iter()
            .map(|call| Call {
                id: call.id,
                method: call.method,
                args: call.args,
            })
            .collect();
        reply.cancelled = self.fake.take_cancelled();
        reply.streams = self.stream_events();

        let children = record::tree();
        let window = self.window;
        let built = self
            .cx
            .update(|app| window.update(app, |_, window, _| tree::build(&children, window)))
            .map_err(|error| Error::new(ErrorKind::Closed, format!("window gone: {error:#}")))?
            .map_err(|error| Error::new(ErrorKind::Closed, format!("tree: {error}")))?;
        self.targets = built.targets;
        if self.sent.as_deref().map(RawValue::get) != Some(built.root.get()) {
            reply.tree = Some(built.root.clone());
            self.sent = Some(built.root);
        }

        reply.raw_text = Shaped::unrecorded(&self.shaped, record::knows);
        Ok(())
    }

    fn stream_events(&mut self) -> Vec<StreamEvent> {
        let mut events = Vec::new();
        let opened: async_channel::Receiver<FakeStream> = self.fake.streams();
        while let Ok(stream) = opened.try_recv() {
            let id = self.next_stream;
            self.next_stream += 1;
            let opened = match stream.name {
                StreamName::Engine => "engine",
                StreamName::GitGraph => "gitgraph",
            };
            events.push(StreamEvent::Opened { stream: id, opened });
            self.streams.push(LiveStream { id, stream });
        }
        self.streams.retain(|live| {
            while let Ok(data) = live.stream.received.try_recv() {
                events.push(StreamEvent::Data {
                    stream: live.id,
                    data: STANDARD.encode(data),
                });
            }
            let closed = live.stream.received.is_closed();
            if closed {
                events.push(StreamEvent::Closed {
                    stream: live.id,
                    closed,
                });
            }
            !closed
        });
        events
    }

    fn retention(&mut self) -> Result<Option<Value>, Error> {
        if !matches!(self.cx, Cx::Plain(_)) {
            return Err(Error::bad("a picture run tracks no entities"));
        }
        // What the last frames and the blinking cursor held goes first: the window keeps its
        // previous frame, and with it what that frame drew.
        if let Cx::Plain(cx) = &self.cx {
            cx.executor().advance_clock(CURSOR_BLINK);
        }
        self.settle()?;
        self.settle()?;
        let Cx::Plain(cx) = &self.cx else {
            return Ok(None);
        };
        let snapshot = &self.before_view;
        let earlier = faults::take();
        // `read`, not `update`: the check panics, and an update would be left half done.
        let alive = leaked(|| cx.read(|app| app.assert_no_new_leaks(snapshot)));
        faults::restore(earlier);
        // One line per handle: an entity counts once.
        let entities: BTreeSet<&str> = alive
            .iter()
            .filter_map(|line| line.strip_prefix("Leaked handle for entity "))
            .filter_map(|line| line.split("):").next())
            .collect();
        let mut live: BTreeMap<&str, usize> = BTreeMap::new();
        for entity in entities {
            let kind = entity.split(" (EntityId(").next().unwrap_or(entity);
            *live.entry(kind).or_default() += 1;
        }
        Ok(Some(json!({ "live": live })))
    }

    /// Ends the context; the result names leaked entities and calls still open.
    pub(crate) fn close(mut self, reply: &mut Reply) -> Value {
        let open = self.fake.open_calls();
        self.close_away();
        let window = self.window;
        // A focused input keeps a library timer (cursor blink) that holds its entity.
        self.cx.update(|app| {
            window.update(app, |_, window, app| window.blur(app)).ok();
        });
        self.cx.run_until_parked();
        self.cx.update(|app| {
            window
                .update(app, |_, window, _| window.remove_window())
                .ok();
        });
        self.cx.run_until_parked();
        // One blink period and no more: work that outlives its view must show as a leak.
        self.cx.executor().advance_clock(CURSOR_BLINK);
        self.cx.run_until_parked();
        if self.whole_app {
            // App-wide stores live as long as their globals: only what outlives those leaks.
            self.cx.update(App::clear_globals);
            self.cx.run_until_parked();
        }
        // Releases what only the window's last frames held.
        self.cx.update(|_| {});
        self.cx.run_until_parked();
        reply.cancelled = self.fake.take_cancelled();
        self.streams.clear();
        // Faults so far are the app's; the leak check below reports by panicking.
        let app_faults = faults::take();
        let snapshot = &self.before_view;
        let cx = &mut self.cx;
        let leaks = leaked(|| cx.update(|app| app.assert_no_new_leaks(snapshot)));
        faults::take();
        reply.errors = app_faults;
        let storage = written(&*self.storage);
        if leaks.is_empty() {
            drop(self);
        } else {
            // Dropping a context with live handles panics again.
            std::mem::forget(self);
        }
        json!({ "leaks": leaks, "open": open, "storage": storage })
    }
}
