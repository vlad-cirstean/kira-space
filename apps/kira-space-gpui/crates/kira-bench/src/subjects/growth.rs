//! Tab views opened and closed over and over: none may stay alive, and memory must level off.

use std::rc::Rc;

use anyhow::{Context as _, Result};
use gpui::{
    AnyView, AnyWeakView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use kira_core::terminals::TerminalStore;
use kira_editor::{DiffView, Editor, EditorLanguage, EditorOptions};
use kira_grid::GridView;

use super::editor::{ORDERS, ORDERS_NEXT, SMALL, repeated};
use super::{grid, log, tabs, terminal};
use crate::env;
use crate::sample::{self, emit};

const ROUNDS: usize = 10;
const TABS: usize = 50;
/// The last rounds, whose memory must agree.
const LEVEL: usize = 3;
const KINDS: [&str; 10] = [
    "grid",
    "editor",
    "diff",
    "log",
    "terminal",
    "console",
    "definition",
    "document",
    "stream",
    "http-request",
];

/// What the window shows: the open tab, or nothing.
struct Slot(Option<AnyView>);

impl Render for Slot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.0.clone())
    }
}

fn held(view: impl Into<AnyView>) -> (AnyView, AnyWeakView) {
    let view = view.into();
    let weak = view.downgrade();
    (view, weak)
}

fn open(kind: &str, tab: &str, window: &mut Window, cx: &mut App) -> (AnyView, AnyWeakView) {
    match kind {
        "grid" => held(cx.new(|_| GridView::new(Rc::new(grid::Synthetic::new(1_000, 8))))),
        "editor" => {
            let options = EditorOptions {
                language: EditorLanguage::Sql,
                label: "bench".into(),
                ..EditorOptions::default()
            };
            held(Editor::new(options, repeated(ORDERS, SMALL), window, cx))
        }
        "diff" => held(cx.new(|cx| {
            let (original, modified) = (repeated(ORDERS, SMALL), repeated(ORDERS_NEXT, SMALL));
            DiffView::new(original, modified, EditorLanguage::Sql, cx)
        })),
        "log" => held(cx.new(|_| log::Page(log::lines(1_000)))),
        _ => held(terminal::view(tab, cx)),
    }
}

async fn rounds(mut cx: gpui::AsyncApp) -> Result<()> {
    let cx = &mut cx;
    cx.update(terminal::fake_shell);
    let (tx, rx) = async_channel::bounded(1);
    let window = env::open_window(cx, move |_, cx| {
        let slot = cx.new(|_| Slot(None));
        tx.try_send(slot.clone()).ok();
        slot.into()
    })
    .await?;
    let slot = rx.recv().await.context("the slot")?;
    let tabs = window.update(cx, |_, window, cx| tabs::Tabs::install(window, cx))?;
    let store = cx.update(TerminalStore::shared);
    let mut closed = Vec::new();
    let mut memory = Vec::new();
    for round in 0..ROUNDS {
        for tab in 0..TABS {
            for kind in KINDS {
                let id = format!("growth-{round}-{tab}");
                let (weak, opened) = window.update(cx, |_, window, cx| {
                    let (view, weak, opened) = if tabs.builds(kind) {
                        let (view, opened) = tabs.open(kind, window, cx)?;
                        let (view, weak) = held(view);
                        (view, weak, Some(opened))
                    } else {
                        let (view, weak) = open(kind, &id, window, cx);
                        (view, weak, None)
                    };
                    slot.update(cx, |slot, cx| {
                        slot.0 = Some(view);
                        cx.notify();
                    });
                    anyhow::Ok((weak, opened))
                })??;
                sample::drawn(window, cx).await?;
                cx.update(|cx| {
                    store.update(cx, |store, cx| store.close(&id, cx));
                    if let Some(opened) = &opened {
                        tabs.close(opened, cx);
                    }
                    slot.update(cx, |slot, cx| {
                        slot.0 = None;
                        cx.notify();
                    });
                });
                sample::drawn(window, cx).await?;
                closed.push(weak);
            }
        }
        sample::settle(cx).await?;
        let rss = sample::rss_mib();
        emit("growth", &format!("round {}", round + 1), "rss_mib", rss);
        memory.push(rss);
    }
    let case = format!("{ROUNDS} rounds of {TABS} tabs");
    // The window keeps its last two frames, and with them what they drew.
    sample::frames(window, cx, 3).await?;
    let alive = closed
        .iter()
        .filter(|weak| weak.upgrade().is_some())
        .count();
    emit("growth", &case, "survivors", alive as f64);
    tabs.ensure_loaded(ROUNDS * TABS)?;
    let last = &memory[memory.len() - LEVEL..];
    let low = last.iter().copied().fold(f64::MAX, f64::min);
    let high = last.iter().copied().fold(f64::MIN, f64::max);
    emit(
        "growth",
        &case,
        "rss_spread_pct",
        (high - low) / low * 100.0,
    );
    Ok(())
}

pub(super) fn run() {
    env::run(rounds);
}
