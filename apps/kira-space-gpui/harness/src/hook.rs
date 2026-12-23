//! JSON line hook for driving an example from a test: find marked elements, send real mouse and key
//! events through the window, read the clipboard. Active only with `KIRA_POC_HOOK=1`; otherwise no
//! thread starts and `mark` and `frame` return the element untouched.
//!
//! `"window":n` picks a window: 0 (default) is the first, the others follow in the order they are
//! first seen open.
//!
//! Requests are one JSON object per stdin line, answers one per stdout line, in order:
//! `{"id":1,"cmd":"find","node":"grid-cell:0:id"}` answers `{"id":1,"result":{..}|null}`, a failure
//! `{"id":1,"error":".."}`. End of stdin quits, so a killed test leaves no window behind.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead as _, Write as _};

use gpui::{
    AnyElement, AnyWindowHandle, AsyncApp, Bounds, ClipboardItem, IntoElement as _, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    PlatformInput, Rgba, ScrollDelta, ScrollEvent, SharedString, Styled, TouchPhase, Window,
    WindowId, canvas, div, point, px, size,
};
use serde_json::{Value, json};

use crate::keys;

pub fn enabled() -> bool {
    std::env::var("KIRA_POC_HOOK").is_ok_and(|v| v == "1")
}

/// Sync rounds a resize may take before it counts as refused.
const RESIZE_ROUNDS: usize = 50;

/// What a test can read about a marked element besides its box.
#[derive(Default)]
pub struct Node {
    pub text: SharedString,
    pub color: Rgba,
    pub background: Option<Rgba>,
    pub font_size: Pixels,
    pub selected: bool,
    /// Values one example needs on top, for example a terminal row's first style.
    pub attrs: Vec<(SharedString, SharedString)>,
}

struct Entry {
    frame: u64,
    rect: Bounds<Pixels>,
    node: Node,
}

#[derive(Default)]
struct Store {
    frame: u64,
    nodes: HashMap<SharedString, Entry>,
}

thread_local! {
    /// One store per window: each window counts its own frames.
    static STORES: RefCell<HashMap<WindowId, Store>> = RefCell::default();
    /// Windows by hook index. Never shrinks, so a closed window keeps its index.
    static WINDOWS: RefCell<Vec<AnyWindowHandle>> = RefCell::default();
    static PRESSED: Cell<Option<MouseButton>> = const { Cell::new(None) };
}

fn with_store<R>(window: &Window, f: impl FnOnce(&mut Store) -> R) -> R {
    let id = window.window_handle().window_id();
    STORES.with_borrow_mut(|stores| f(stores.entry(id).or_default()))
}

/// Adds a zero-size child that starts a new frame in the store when the tree is prepainted. Put it
/// first among the root's children: later marks of the same frame then count as present, marks
/// of elements that stopped being built (scrolled away) do not.
pub fn frame<E: ParentElement>(el: E) -> E {
    if !enabled() {
        return el;
    }
    el.child(canvas(
        |_, window, _| {
            with_store(window, |s| {
                s.frame += 1;
                let frame = s.frame;
                s.nodes.retain(|_, e| e.frame + 1 >= frame);
            });
        },
        |_, (), _, _| {},
    ))
}

/// Records the element's box and `node` under `id` each frame. `el` must be positioned
/// (`relative`) so the full-size child lines up with it. The child adds no hitbox.
pub fn mark<E: ParentElement>(el: E, id: impl Into<SharedString>, node: Node) -> E {
    if !enabled() {
        return el;
    }
    let id = id.into();
    el.child(
        canvas(
            move |bounds, window, _| {
                with_store(window, |s| {
                    let frame = s.frame;
                    s.nodes.insert(
                        id,
                        Entry {
                            frame,
                            rect: bounds,
                            node,
                        },
                    );
                });
            },
            |_, (), _, _| {},
        )
        // Without insets an absolute child sits at its static position, which padding and
        // `justify_end` move.
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// A text child. With the hook on it is a relative div marked under `id`, so the box is the
/// text's own; off, the bare text.
pub fn text_child(text: SharedString, id: impl Into<SharedString>, node: Node) -> AnyElement {
    if !enabled() {
        return text.into_any_element();
    }
    mark(div().relative(), id, node)
        .child(text)
        .into_any_element()
}

/// `#rrggbb`, or `#rrggbbaa` when not opaque.
pub fn hex(c: impl Into<Rgba>) -> String {
    let c = c.into();
    let byte = |v: f32| (v * 255.0).round() as u8;
    let (r, g, b, a) = (byte(c.r), byte(c.g), byte(c.b), byte(c.a));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// Two decimals; zero never carries a sign.
pub fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0 + 0.0
}

fn node_json(id: &str, e: &Entry) -> Value {
    json!({
        "id": id,
        "x": round2(f32::from(e.rect.origin.x)),
        "y": round2(f32::from(e.rect.origin.y)),
        "w": round2(f32::from(e.rect.size.width)),
        "h": round2(f32::from(e.rect.size.height)),
        "text": e.node.text,
        "color": hex(e.node.color),
        "background": e.node.background.map(hex),
        "fontSize": round2(f32::from(e.node.font_size)),
        "selected": e.node.selected,
        "attrs": e
            .node
            .attrs
            .iter()
            .map(|(k, v)| (k.to_string(), Value::from(v.as_str())))
            .collect::<serde_json::Map<_, _>>(),
    })
}

fn modifiers(list: &Value) -> Result<Modifiers, String> {
    let mut m = Modifiers::default();
    for name in list.as_array().into_iter().flatten() {
        match name.as_str() {
            Some("shift") => m.shift = true,
            Some("ctrl" | "control") => m.control = true,
            Some("alt") => m.alt = true,
            Some("cmd" | "meta") => m.platform = true,
            _ => return Err(format!("unknown modifier {name}")),
        }
    }
    Ok(m)
}

fn number(req: &Value, key: &str) -> Result<f32, String> {
    req[key]
        .as_f64()
        .map(|v| v as f32)
        .ok_or_else(|| format!("{key} must be a number"))
}

fn string<'a>(req: &'a Value, key: &str) -> Result<&'a str, String> {
    req[key]
        .as_str()
        .ok_or_else(|| format!("{key} must be a string"))
}

/// Runs the hook until stdin ends, then quits the app.
pub async fn serve(window: AnyWindowHandle, cx: &mut AsyncApp) {
    let (tx, rx) = async_channel::unbounded::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send_blocking(line).is_err() {
                return;
            }
        }
    });
    while let Ok(line) = rx.recv().await {
        let request = serde_json::from_str::<Value>(&line).map_err(|e| format!("bad JSON: {e}"));
        let (id, outcome) = match request {
            Ok(req) => (req["id"].clone(), command(window, cx, &req).await),
            Err(message) => (Value::Null, Err(message)),
        };
        let answer = match &outcome {
            Ok(result) => json!({ "id": id, "result": result }),
            Err(message) => json!({ "id": id, "error": message }),
        };
        let mut out = std::io::stdout().lock();
        writeln!(out, "{answer}").ok();
        out.flush().ok();
        if outcome.as_ref().is_ok_and(|v| v == "quit") {
            break;
        }
    }
    cx.update(|app| app.quit());
}

/// Two frames after a refresh: the second callback runs before the draw that follows the first, so
/// the first draw, and every mark in it, is finished.
async fn sync(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(), String> {
    for round in 0..2 {
        let (tx, rx) = async_channel::bounded::<()>(1);
        cx.update(|app| {
            window.update(app, |_, win, _| {
                win.on_next_frame(move |_, _| {
                    tx.try_send(()).ok();
                });
                if round == 0 {
                    win.refresh();
                }
            })
        })
        .map_err(|e| format!("window gone: {e:#}"))?;
        rx.recv().await.map_err(|_| "window closed".to_owned())?;
    }
    Ok(())
}

fn target(
    main: AnyWindowHandle,
    cx: &mut AsyncApp,
    req: &Value,
) -> Result<AnyWindowHandle, String> {
    let index = req["window"].as_u64().unwrap_or(0) as usize;
    let open = cx.update(|app| app.windows());
    WINDOWS.with_borrow_mut(|seen| {
        for window in std::iter::once(main).chain(open) {
            if !seen.contains(&window) {
                seen.push(window);
            }
        }
        seen.get(index)
            .copied()
            .ok_or_else(|| format!("no window {index}"))
    })
}

fn read_store(window: AnyWindowHandle, f: impl FnOnce(&Store) -> Value) -> Value {
    STORES.with_borrow_mut(|stores| f(stores.entry(window.window_id()).or_default()))
}

fn send(window: AnyWindowHandle, cx: &mut AsyncApp, event: PlatformInput) -> Result<Value, String> {
    cx.update(|app| {
        window.update(app, |_, win, app| {
            win.dispatch_event(event, app);
        })
    })
    .map_err(|e| format!("window gone: {e:#}"))?;
    Ok(Value::Null)
}

/// The platform applies a resize later, so this waits until the window reports the new size.
async fn resize(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    width: f32,
    height: f32,
) -> Result<Value, String> {
    cx.update(|app| window.update(app, |_, win, _| win.resize(size(px(width), px(height)))))
        .map_err(|e| format!("window gone: {e:#}"))?;
    for _ in 0..RESIZE_ROUNDS {
        sync(window, cx).await?;
        let now = cx
            .update(|app| window.update(app, |_, win, _| win.viewport_size()))
            .map_err(|e| format!("window gone: {e:#}"))?;
        if (f32::from(now.width) - width).abs() < 1.0
            && (f32::from(now.height) - height).abs() < 1.0
        {
            return Ok(Value::Null);
        }
    }
    Err(format!("window did not reach {width}x{height}"))
}

/// Runs one request. `main` is window 0.
pub async fn command(
    main: AnyWindowHandle,
    cx: &mut AsyncApp,
    req: &Value,
) -> Result<Value, String> {
    let window = target(main, cx, req)?;
    match string(req, "cmd")? {
        "frame" => sync(window, cx).await.map(|()| Value::Null),
        "find" => {
            let id = string(req, "node")?;
            sync(window, cx).await?;
            Ok(read_store(window, |s| {
                s.nodes
                    .get(id)
                    .filter(|e| e.frame == s.frame)
                    .map_or(Value::Null, |e| node_json(id, e))
            }))
        }
        "nodes" => {
            let prefix = string(req, "prefix")?;
            sync(window, cx).await?;
            Ok(read_store(window, |s| {
                let mut list: Vec<_> = s
                    .nodes
                    .iter()
                    .filter(|(id, e)| e.frame == s.frame && id.starts_with(prefix))
                    .map(|(id, e)| node_json(id, e))
                    .collect();
                list.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
                Value::Array(list)
            }))
        }
        "mouse" => {
            let position = point(px(number(req, "x")?), px(number(req, "y")?));
            let modifiers = modifiers(&req["modifiers"])?;
            let clicks = req["clicks"].as_u64().unwrap_or(1) as usize;
            let button = match req["button"].as_str() {
                None | Some("left") => MouseButton::Left,
                Some("right") => MouseButton::Right,
                Some(other) => return Err(format!("unknown button {other}")),
            };
            let event = match string(req, "type")? {
                "move" => PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: PRESSED.get(),
                    modifiers,
                }),
                "down" => {
                    PRESSED.set(Some(button));
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position,
                        modifiers,
                        click_count: clicks,
                        first_mouse: false,
                    })
                }
                "up" => {
                    PRESSED.set(None);
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position,
                        modifiers,
                        click_count: clicks,
                    })
                }
                other => return Err(format!("unknown mouse type {other}")),
            };
            send(window, cx, event)
        }
        // `dx` and `dy` as in a DOM wheel event; GPUI's delta moves the content, so it is negated.
        "wheel" => {
            let position = point(px(number(req, "x")?), px(number(req, "y")?));
            let delta = point(px(-number(req, "dx")?), px(-number(req, "dy")?));
            send(
                window,
                cx,
                PlatformInput::Scroll(ScrollEvent {
                    position,
                    delta: ScrollDelta::Pixels(delta),
                    modifiers: modifiers(&req["modifiers"])?,
                    touch_phase: TouchPhase::Moved,
                    ..Default::default()
                }),
            )
        }
        "resize" => resize(window, cx, number(req, "width")?, number(req, "height")?).await,
        "key" => {
            let key = keys::keystroke(string(req, "key")?).map_err(|e| format!("{e:#}"))?;
            dispatch(window, cx, vec![key])
        }
        "text" => {
            let steps = keys::text(string(req, "text")?).map_err(|e| format!("{e:#}"))?;
            dispatch(window, cx, steps.into_iter().map(|(_, k)| k).collect())
        }
        "clipboard" => Ok(cx
            .update(|app| app.read_from_clipboard().and_then(|c| c.text()))
            .map_or(Value::Null, Value::String)),
        "set_clipboard" => {
            let text = string(req, "text")?.to_owned();
            cx.update(|app| app.write_to_clipboard(ClipboardItem::new_string(text)));
            Ok(Value::Null)
        }
        "quit" => Ok(json!("quit")),
        other => Err(format!("unknown command {other}")),
    }
}

/// Whether every keystroke was handled.
fn dispatch(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
    keystrokes: Vec<gpui::Keystroke>,
) -> Result<Value, String> {
    let handled = cx
        .update(|app| {
            window.update(app, |_, win, app| {
                let mut handled = true;
                for k in keystrokes {
                    handled &= win.dispatch_keystroke(k, app);
                }
                handled
            })
        })
        .map_err(|e| format!("window gone: {e:#}"))?;
    Ok(Value::Bool(handled))
}
