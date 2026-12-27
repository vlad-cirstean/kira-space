//! The app's one global chord. Presses come from `global-hotkey`'s own thread (X11) or the run loop
//! (macOS) and wake the foreground through a channel; nothing polls.

use std::rc::Rc;

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::{App, Global};

use kira_core::log;

type Fired = Rc<dyn Fn(&str, &mut App)>;

struct Chord {
    accelerator: String,
    hotkey: HotKey,
}

struct Shortcuts {
    fired: Fired,
    /// Made at the first registration: it takes a connection to the display.
    manager: Option<GlobalHotKeyManager>,
    chord: Option<Chord>,
}

impl Global for Shortcuts {}

/// Once, before the first [`register`]. `fired` gets the accelerator of each press.
pub fn install(fired: impl Fn(&str, &mut App) + 'static, cx: &mut App) {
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
    if cx.global::<Shortcuts>().manager.is_none() {
        let manager = start(cx)?;
        cx.global_mut::<Shortcuts>().manager = Some(manager);
    }
    let shortcuts = cx.global_mut::<Shortcuts>();
    let Some(manager) = &shortcuts.manager else {
        return Err(anyhow!("no shortcut manager"));
    };
    // Another spelling of the held chord: registering it again would be refused.
    let held = shortcuts.chord.as_ref().map(|chord| chord.hotkey);
    if held != Some(hotkey) {
        manager.register(hotkey)?;
        if let Some(old) = held
            && let Err(error) = manager.unregister(old)
        {
            log::error("shortcut", "cannot release the old chord", Some(&error));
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
    }
    Ok(())
}

/// The manager, with its presses brought to the foreground.
fn start(cx: &mut App) -> Result<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new()?;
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
    Ok(manager)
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
