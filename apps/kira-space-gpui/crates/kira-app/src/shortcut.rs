//! The app's one global chord. Presses come from `global-hotkey`'s own thread (X11) or the run loop
//! (macOS) and wake the foreground through a channel; nothing polls.

use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::{App, Global};

use kira_core::log;

type Fired = Rc<dyn Fn(&str, &mut App)>;

/// `global-hotkey` 0.11 never flushes its X11 ungrab: only closing the manager's connection
/// releases a chord there.
const RELEASE_BY_DROP: bool = cfg!(target_os = "linux");

/// The dropped manager's thread closes its connection at its next 50 ms poll, so a chord released
/// this recently may still be held by this app.
const DROP_SETTLES: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_millis(10);

struct Chord {
    accelerator: String,
    hotkey: HotKey,
}

struct Shortcuts {
    fired: Fired,
    /// Made at a registration: it takes a connection to the display.
    manager: Option<GlobalHotKeyManager>,
    chord: Option<Chord>,
    /// When a manager that held a chord was last dropped.
    dropped: Option<Instant>,
}

impl Global for Shortcuts {}

/// Once, before the first [`register`]. `fired` gets the accelerator of each press.
pub fn install(fired: impl Fn(&str, &mut App) + 'static, cx: &mut App) {
    listen(cx);
    cx.set_global(Shortcuts {
        fired: Rc::new(fired),
        manager: None,
        chord: None,
        dropped: None,
    });
}

/// Makes `accelerator` the registered chord. The old one is released once the new one holds, so a
/// refusal keeps it. Call on the main thread.
pub fn register(accelerator: &str, cx: &mut App) -> Result<()> {
    let hotkey: HotKey = accelerator
        .parse()
        .map_err(|error| anyhow!("{accelerator}: {error}"))?;
    let now = cx.background_executor().now();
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
                let recent = shortcuts
                    .dropped
                    .is_some_and(|at| now.duration_since(at) < DROP_SETTLES);
                register_released(&manager, hotkey, recent)?;
                if shortcuts.manager.replace(manager).is_some() && held.is_some() {
                    shortcuts.dropped = Some(now);
                }
            }
        }
    }
    shortcuts.chord = Some(Chord {
        accelerator: accelerator.to_owned(),
        hotkey,
    });
    Ok(())
}

/// Registers `hotkey`. With a manager of this app just dropped, a refusal may be its own: retries
/// until that connection is closed.
fn register_released(
    manager: &GlobalHotKeyManager,
    hotkey: HotKey,
    recent: bool,
) -> global_hotkey::Result<()> {
    let mut tries = if recent {
        DROP_SETTLES.as_millis() / RETRY.as_millis()
    } else {
        0
    };
    loop {
        match manager.register(hotkey) {
            Err(global_hotkey::Error::AlreadyRegistered(_)) if tries > 0 => {
                tries -= 1;
                std::thread::sleep(RETRY);
            }
            result => return result,
        }
    }
}

/// Releases `accelerator`; nothing to do when another chord replaced it.
pub fn unregister(accelerator: &str, cx: &mut App) -> Result<()> {
    let now = cx.background_executor().now();
    let shortcuts = cx.global_mut::<Shortcuts>();
    if let Some(chord) = &shortcuts.chord
        && chord.accelerator == accelerator
        && let Some(manager) = &shortcuts.manager
    {
        manager.unregister(chord.hotkey)?;
        shortcuts.chord = None;
        if RELEASE_BY_DROP {
            shortcuts.manager = None;
            shortcuts.dropped = Some(now);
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
