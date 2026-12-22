//! The global shortcut. Events come from the crate's own thread (X11) or the run loop (macOS) and
//! wake the foreground executor through a channel; nothing here polls.

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::{App, Global};

/// The app's default capture chord (`model.DefaultCaptureHotkey`).
pub(crate) const CHORD: &str = "CmdOrCtrl+Shift+K";

/// Keeps the registration alive.
struct Registration(#[expect(dead_code)] GlobalHotKeyManager);

impl Global for Registration {}

/// Registers `CHORD` and calls `fired` once per press. Call on the main thread.
pub(crate) fn register(cx: &mut App, fired: impl Fn(&mut App) + 'static) -> Result<()> {
    let hotkey: HotKey = CHORD.parse().map_err(|e| anyhow!("{CHORD}: {e}"))?;
    let (tx, rx) = async_channel::unbounded();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        tx.try_send(event).ok();
    }));
    let manager = GlobalHotKeyManager::new()?;
    manager.register(hotkey)?;
    cx.set_global(Registration(manager));
    cx.spawn(async move |cx| {
        while let Ok(event) = rx.recv().await {
            if event.id == hotkey.id() && event.state == HotKeyState::Pressed {
                cx.update(|cx| fired(cx));
            }
        }
    })
    .detach();
    Ok(())
}
