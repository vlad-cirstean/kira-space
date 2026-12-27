//! The app's one global chord. Presses come from `global-hotkey`'s own thread (X11) or the run loop
//! (macOS) and wake the foreground through a channel; nothing polls.

use std::rc::Rc;

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::{App, Global};

use kira_core::log;

type Fired = Rc<dyn Fn(&str, &mut App)>;

/// `global-hotkey` 0.11 never flushes its X11 ungrab: only closing the manager's connection
/// releases a chord there.
const RELEASE_BY_DROP: bool = cfg!(target_os = "linux");

struct Chord {
    accelerator: String,
    hotkey: HotKey,
}

struct Shortcuts {
    fired: Fired,
    /// Made at a registration: it takes a connection to the display.
    manager: Option<GlobalHotKeyManager>,
    chord: Option<Chord>,
}

impl Global for Shortcuts {}

/// Once, before the first [`register`]. `fired` gets the accelerator of each press.
pub fn install(fired: impl Fn(&str, &mut App) + 'static, cx: &mut App) {
    listen(cx);
    cx.set_global(Shortcuts {
        fired: Rc::new(fired),
        manager: None,
        chord: None,
    });
}

/// Makes `accelerator` the registered chord. The old one is released once the new one holds, so a
/// refusal keeps it. Call on the main thread.
pub fn register(accelerator: &str, cx: &mut App) -> Result<()> {
    let hotkey: HotKey = accelerator
        .parse()
        .map_err(|error| anyhow!("{accelerator}: {error}"))?;
    let shortcuts = cx.global_mut::<Shortcuts>();
    // Another spelling of the held chord: registering it again would be refused.
    let held = shortcuts.chord.as_ref().map(|chord| chord.hotkey);
    if held != Some(hotkey) {
        match &shortcuts.manager {
            Some(manager) if !(RELEASE_BY_DROP && held.is_some()) => {
                manager.register(hotkey)?;
                if let Some(old) = held
                    && let Err(error) = manager.unregister(old)
                {
                    log::error("shortcut", "cannot release the old chord", Some(&error));
                }
            }
            _ => {
                let manager = GlobalHotKeyManager::new()?;
                manager.register(hotkey)?;
                shortcuts.manager = Some(manager);
            }
        }
    }
    shortcuts.chord = Some(Chord {
        accelerator: accelerator.to_owned(),
        hotkey,
    });
    Ok(())
}

/// Releases `accelerator`; nothing to do when another chord replaced it.
pub fn unregister(accelerator: &str, cx: &mut App) -> Result<()> {
    let shortcuts = cx.global_mut::<Shortcuts>();
    if let Some(chord) = &shortcuts.chord
        && chord.accelerator == accelerator
        && let Some(manager) = &shortcuts.manager
    {
        manager.unregister(chord.hotkey)?;
        shortcuts.chord = None;
        if RELEASE_BY_DROP {
            shortcuts.manager = None;
        }
    }
    Ok(())
}

/// Brings every manager's presses to the foreground.
fn listen(cx: &mut App) {
    let (tx, rx) = async_channel::unbounded();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        tx.try_send(event).ok();
    }));
    cx.spawn(async move |cx| {
        while let Ok(event) = rx.recv().await {
            if event.state == HotKeyState::Pressed {
                cx.update(|cx| pressed(event.id, cx));
            }
        }
    })
    .detach();
}

fn pressed(id: u32, cx: &mut App) {
    let shortcuts = cx.global::<Shortcuts>();
    let Some(chord) = shortcuts
        .chord
        .as_ref()
        .filter(|chord| chord.hotkey.id() == id)
    else {
        return;
    };
    let (fired, accelerator) = (shortcuts.fired.clone(), chord.accelerator.clone());
    fired(&accelerator, cx);
}
