//! JSON line hook for driving an example from a test: find marked elements, send real mouse and key
//! events through the window, read the clipboard. Active only with `KIRA_POC_HOOK=1`; otherwise no
//! thread starts and `mark` and `frame` return the element untouched.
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
    PlatformInput, Rgba, SharedString, Styled, canvas, div, point, px,
};
use serde_json::{Value, json};

use crate::keys;

pub fn enabled() -> bool {
    std::env::var("KIRA_POC_HOOK").is_ok_and(|v| v == "1")
}

/// What a test can read about a marked element besides its box.
pub struct Node {
    pub text: SharedString,
    pub color: Rgba,
    pub background: Option<Rgba>,
    pub font_size: Pixels,
    pub selected: bool,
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
    static STORE: RefCell<Store> = RefCell::default();
    static PRESSED: Cell<Option<MouseButton>> = const { Cell::new(None) };
}

/// Adds a zero-size child that starts a new frame in the store when the tree is prepainted. Put it
/// first among the root's children: later marks of the same frame then count as present, marks
/// of elements that stopped being built (scrolled away) do not.
pub fn frame<E: ParentElement>(el: E) -> E {
    if !enabled() {
        return el;
    }
    el.child(canvas(
        |_, _, _| {
            STORE.with_borrow_mut(|s| {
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
            move |bounds, _, _| {
                STORE.with_borrow_mut(|s| {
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
        .absolute()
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

fn hex(c: Rgba) -> String {
    let byte = |v: f32| (v * 255.0).round() as u8;
    let (r, g, b, a) = (byte(c.r), byte(c.g), byte(c.b), byte(c.a));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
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
        let _ = writeln!(out, "{answer}");
        let _ = out.flush();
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
                    let _ = tx.try_send(());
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

async fn command(window: AnyWindowHandle, cx: &mut AsyncApp, req: &Value) -> Result<Value, String> {
    match string(req, "cmd")? {
        "frame" => sync(window, cx).await.map(|()| Value::Null),
        "find" => {
            let id = string(req, "node")?;
            sync(window, cx).await?;
            Ok(STORE.with_borrow(|s| {
                s.nodes
                    .get(id)
                    .filter(|e| e.frame == s.frame)
                    .map_or(Value::Null, |e| node_json(id, e))
            }))
        }
        "nodes" => {
            let prefix = string(req, "prefix")?;
            sync(window, cx).await?;
            Ok(STORE.with_borrow(|s| {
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
            let event = match string(req, "type")? {
                "move" => PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: PRESSED.get(),
                    modifiers,
                }),
                "down" => {
                    PRESSED.set(Some(MouseButton::Left));
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers,
                        click_count: clicks,
                        first_mouse: false,
                    })
                }
                "up" => {
                    PRESSED.set(None);
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers,
                        click_count: clicks,
                    })
                }
                other => return Err(format!("unknown mouse type {other}")),
            };
            cx.update(|app| {
                window.update(app, |_, win, app| {
                    win.dispatch_event(event, app);
                })
            })
            .map_err(|e| format!("window gone: {e:#}"))?;
            Ok(Value::Null)
        }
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
