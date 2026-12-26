//! One terminal model per tab. It lives from the launch to the end of the session, so output is
//! parsed and modes are kept while no view shows the tab.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{self, Config};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor, Rgb, StdSyncHandler};
use gpui::{App, AppContext as _, Context, Entity, FutureExt as _, Global, Subscription, Task};
use kira_core::tabs::Tabs;
use kira_core::terminals::TerminalStore;

use crate::serialize::serialize;

/// Scrollback limits of the web renderer.
const AGENT_SCROLLBACK: usize = 1_000;
const DEFAULT_SCROLLBACK: usize = 5_000;
const START: WindowSize = WindowSize {
    num_lines: 24,
    num_cols: 80,
    cell_width: 8,
    cell_height: 16,
};

/// Sends the model's replies (cursor reports, colour queries) back to the process.
#[derive(Clone)]
pub(crate) struct Proxy {
    replies: async_channel::Sender<Vec<u8>>,
    size: Rc<Cell<WindowSize>>,
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => text,
            Event::ColorRequest(index, format) => {
                let c = kira_ui::ansi::indexed(index);
                format(Rgb {
                    r: c.0,
                    g: c.1,
                    b: c.2,
                })
            }
            Event::TextAreaSizeRequest(format) => format(self.size.get()),
            _ => return,
        };
        self.replies.try_send(reply.into_bytes()).ok();
    }
}

pub(crate) struct Model {
    pub term: Term<Proxy>,
    parser: Processor<StdSyncHandler>,
}

pub(crate) struct Screen {
    pub model: Rc<RefCell<Model>>,
    size: Rc<Cell<WindowSize>>,
    _pump: Task<()>,
}

impl Screen {
    fn new(tab_id: &str, scrollback: usize, cx: &mut Context<Self>) -> Self {
        let (replies, answered) = async_channel::unbounded::<Vec<u8>>();
        let (wake, woken) = async_channel::bounded::<()>(1);
        let store = TerminalStore::shared(cx);
        // What the session runs at: a screen handed over from another window is written for it.
        let held = store.read(cx).terminals.last_size(tab_id);
        let start = held.map_or(START, |(cols, rows)| WindowSize {
            num_cols: cols.clamp(2, i64::from(u16::MAX)) as u16,
            num_lines: rows.clamp(1, i64::from(u16::MAX)) as u16,
            ..START
        });
        let size = Rc::new(Cell::new(start));
        let config = Config {
            scrolling_history: scrollback,
            // As the web's `cursorBlink: true`.
            default_cursor_style: CursorStyle {
                shape: CursorShape::Block,
                blinking: true,
            },
            ..Default::default()
        };
        let dimensions = TermSize::new(start.num_cols.into(), start.num_lines.into());
        let proxy = Proxy {
            replies,
            size: size.clone(),
        };
        let model = Rc::new(RefCell::new(Model {
            term: Term::new(config, &dimensions, proxy),
            parser: Processor::new(),
        }));
        store.update(cx, |store, _| {
            let written = model.clone();
            let model = model.clone();
            store.terminals.attach_sink(tab_id, move |bytes| {
                let mut model = model.borrow_mut();
                let Model { term, parser } = &mut *model;
                parser.advance(term, bytes);
                drop(model);
                // One pending wake is enough: the view reads the newest state when it draws.
                wake.try_send(()).ok();
            });
            store.terminals.attach_serializer(tab_id, move |max_bytes| {
                serialize(&mut written.borrow_mut().term, max_bytes)
            });
        });
        let (id, parsed) = (tab_id.to_owned(), model.clone());
        let pump = cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            loop {
                let held = parsed
                    .borrow()
                    .parser
                    .sync_timeout()
                    .sync_timeout()
                    .map(|at| at.saturating_duration_since(executor.now()));
                let woke = match held {
                    Some(wait) => woken.recv().with_timeout(wait, &executor).await,
                    None => Ok(woken.recv().await),
                };
                match woke {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) => return,
                    // A synchronized update that was never closed: apply what it held.
                    Err(_) => {
                        let mut model = parsed.borrow_mut();
                        let Model { term, parser } = &mut *model;
                        parser.stop_sync(term);
                    }
                }
                let alive = this.update(cx, |_, cx| {
                    while let Ok(reply) = answered.try_recv() {
                        store.read(cx).write(&id, reply, cx);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        });
        Self {
            model,
            size,
            _pump: pump,
        }
    }

    pub(crate) fn resize(&self, size: WindowSize) {
        self.size.set(size);
        let dimensions = TermSize::new(size.num_cols.into(), size.num_lines.into());
        self.model.borrow_mut().term.resize(dimensions);
    }
}

pub(crate) fn term(model: &Rc<RefCell<Model>>) -> std::cell::RefMut<'_, term::Term<Proxy>> {
    std::cell::RefMut::map(model.borrow_mut(), |model| &mut model.term)
}

/// The last `count` lines a tab's terminal shows; empty for a tab without a screen.
pub fn tail_text(tab_id: &str, count: usize, cx: &App) -> String {
    let Some(screen) = cx
        .try_global::<Screens>()
        .and_then(|screens| screens.by_tab.get(tab_id))
    else {
        return String::new();
    };
    crate::serialize::tail(&screen.read(cx).model.borrow().term, count)
}

struct Screens {
    by_tab: HashMap<String, Entity<Screen>>,
    _watch: Subscription,
}

impl Global for Screens {}

/// Gives every session a screen from the moment it is registered, so its output is parsed, its
/// queries are answered and its modes are kept before any view shows the tab.
pub fn watch_sessions(cx: &mut App) {
    if cx.has_global::<Screens>() {
        return;
    }
    let store = TerminalStore::shared(cx);
    let watch = cx.observe(&store, |store, cx| {
        let store = store.read(cx);
        let screens = &cx.global::<Screens>().by_tab;
        let gone: Vec<String> = screens
            .keys()
            .filter(|id| store.session(id).is_none())
            .cloned()
            .collect();
        // A session without a sink is new, or was registered again since its screen was made.
        let new: Vec<String> = store
            .terminals
            .sessions()
            .filter(|s| !store.terminals.has_sink(&s.tab_id))
            .map(|s| s.tab_id.clone())
            .collect();
        for id in gone.iter().chain(&new) {
            cx.global_mut::<Screens>().by_tab.remove(id);
        }
        for id in new {
            let kind = launch_kind(&id, cx);
            screen(&id, &kind, cx);
        }
    });
    cx.set_global(Screens {
        by_tab: HashMap::new(),
        _watch: watch,
    });
}

/// What the tab runs. Only an agent the Agents module launched has no tab record.
fn launch_kind(tab_id: &str, cx: &App) -> String {
    let record = cx
        .try_global::<Tabs>()
        .and_then(|tabs| tabs.0.find(tab_id, cx));
    let Some(record) = record else {
        return "agent".to_owned();
    };
    let kind = record.state.get("launchKind").and_then(|v| v.as_str());
    kind.unwrap_or("shell").to_owned()
}

/// The screen of `tab_id`, made on first use. The session must be registered already.
pub(crate) fn screen(tab_id: &str, launch_kind: &str, cx: &mut App) -> Entity<Screen> {
    watch_sessions(cx);
    if let Some(screen) = cx.global::<Screens>().by_tab.get(tab_id) {
        return screen.clone();
    }
    let scrollback = if launch_kind == "agent" {
        AGENT_SCROLLBACK
    } else {
        DEFAULT_SCROLLBACK
    };
    let screen = cx.new(|cx| Screen::new(tab_id, scrollback, cx));
    cx.global_mut::<Screens>()
        .by_tab
        .insert(tab_id.to_owned(), screen.clone());
    screen
}
