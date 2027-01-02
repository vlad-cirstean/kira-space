//! The one global chord, applied from the settings. A new chord is registered before the old one
//! is released, so a refusal keeps the old one.

use std::sync::Mutex;

use kira_base::sync::lock;
use kira_service::BoxFuture;
use kira_wire::shell::HotkeyState;

const OFF: &str = "off";
const ACTIVE: &str = "active";
/// Asked of the Wayland portal, binding unconfirmed.
const REQUESTED: &str = "requested";
const FAILED: &str = "failed";

/// A Wayland session: the session type wins, else a Wayland display.
pub fn on_wayland() -> bool {
    let kind = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    match kind.to_lowercase().as_str() {
        "wayland" => true,
        "x11" => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()),
    }
}

/// Whether window positions are global: not on Wayland, unless GTK is told to use X11.
pub(crate) fn positions_known(wayland: bool) -> bool {
    let x11 = std::env::var("GDK_BACKEND").is_ok_and(|v| v.contains("x11"));
    !cfg!(target_os = "linux") || x11 || !wayland
}

pub(crate) trait Shortcuts: Sync {
    fn register(&self, accelerator: String) -> BoxFuture<'_, Result<(), String>>;
    fn unregister(&self, accelerator: String) -> BoxFuture<'_, ()>;
}

#[derive(Default)]
pub(crate) struct Hotkey {
    /// The registered chord, empty for none. Held over the calls, so that two applies never mix.
    bound: tokio::sync::Mutex<String>,
    state: Mutex<Option<HotkeyState>>,
}

impl Hotkey {
    pub(crate) fn state(&self) -> HotkeyState {
        lock(&self.state).clone().unwrap_or_else(|| HotkeyState {
            state: OFF.to_owned(),
            ..HotkeyState::default()
        })
    }

    /// Makes `accelerator` the one registered chord, none when not `enabled`. Gives the new state
    /// when it changed.
    pub(crate) async fn apply(
        &self,
        shortcuts: &dyn Shortcuts,
        wayland: bool,
        enabled: bool,
        accelerator: String,
    ) -> Option<HotkeyState> {
        let mut bound = self.bound.lock().await;
        let mut next = HotkeyState {
            state: OFF.to_owned(),
            accelerator: accelerator.clone(),
            reason: String::new(),
        };
        let mut refused = None;
        if enabled && accelerator != *bound {
            match shortcuts.register(accelerator.clone()).await {
                Ok(()) => {
                    let previous = std::mem::replace(&mut *bound, accelerator);
                    if !previous.is_empty() {
                        shortcuts.unregister(previous).await;
                    }
                }
                Err(why) => refused = Some(why),
            }
        } else if !enabled && !bound.is_empty() {
            shortcuts.unregister(std::mem::take(&mut *bound)).await;
        }
        if let Some(why) = refused {
            next.state = FAILED.to_owned();
            next.reason = why;
        } else if enabled {
            let state = if wayland { REQUESTED } else { ACTIVE };
            next.state = state.to_owned();
        }
        let before = self.state();
        *lock(&self.state) = Some(next.clone());
        (next != before).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        held: Mutex<Vec<String>>,
        refuse: Mutex<bool>,
    }

    impl Shortcuts for Fake {
        fn register(&self, accelerator: String) -> BoxFuture<'_, Result<(), String>> {
            Box::pin(async move {
                if *lock(&self.refuse) {
                    return Err("held by another app".to_owned());
                }
                lock(&self.held).push(accelerator);
                Ok(())
            })
        }

        fn unregister(&self, accelerator: String) -> BoxFuture<'_, ()> {
            Box::pin(async move { lock(&self.held).retain(|a| *a != accelerator) })
        }
    }

    #[tokio::test]
    async fn a_refused_chord_keeps_the_old_one() {
        let (hotkey, fake) = (Hotkey::default(), Fake::default());
        let first = hotkey.apply(&fake, false, true, "a".into()).await;
        assert_eq!(first.unwrap().state, ACTIVE);
        assert!(hotkey.apply(&fake, false, true, "a".into()).await.is_none());
        *lock(&fake.refuse) = true;
        let refused = hotkey.apply(&fake, false, true, "b".into()).await.unwrap();
        assert_eq!(
            (refused.state.as_str(), refused.accelerator.as_str()),
            (FAILED, "b")
        );
        assert_eq!(*lock(&fake.held), ["a"]);
        *lock(&fake.refuse) = false;
        hotkey.apply(&fake, true, true, "b".into()).await;
        assert_eq!(hotkey.state().state, REQUESTED);
        assert_eq!(*lock(&fake.held), ["b"]);
        hotkey.apply(&fake, false, false, "b".into()).await;
        assert!(lock(&fake.held).is_empty());
        assert_eq!(hotkey.state().state, OFF);
    }
}
