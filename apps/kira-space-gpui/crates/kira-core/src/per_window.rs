//! One entity of a type per window, made at first use and dropped with the window.

use std::collections::HashMap;

use gpui::{App, AppContext as _, Context, Entity, Global, Window};

pub struct PerWindow<T: 'static>(HashMap<String, Entity<T>>);

impl<T: 'static> Default for PerWindow<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T: 'static> Global for PerWindow<T> {}

/// How each type in use forgets a window.
#[derive(Default)]
struct Forgetters(Vec<fn(&str, &mut App)>);

impl Global for Forgetters {}

impl<T: 'static> PerWindow<T> {
    pub fn of(
        window_key: &str,
        cx: &mut App,
        make: impl FnOnce(&mut Context<T>) -> T,
    ) -> Entity<T> {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
            cx.default_global::<Forgetters>().0.push(Self::forget);
        }
        if let Some(found) = cx.global::<Self>().0.get(window_key) {
            return found.clone();
        }
        let entity = cx.new(make);
        cx.global_mut::<Self>()
            .0
            .insert(window_key.to_owned(), entity.clone());
        entity
    }

    /// The window's entity, if one was made.
    pub fn get(window_key: &str, cx: &App) -> Option<Entity<T>> {
        cx.try_global::<Self>()?.0.get(window_key).cloned()
    }

    pub fn forget(window_key: &str, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>().0.remove(window_key);
        }
    }
}

/// Runs `forget` for every closed window: state a window holds outside one entity. Call it once,
/// when that state is first made.
pub fn on_forget(forget: fn(&str, &mut App), cx: &mut App) {
    cx.default_global::<Forgetters>().0.push(forget);
}

/// [`PerWindow`] for an entity that needs the window to be made, at first use.
pub fn in_window<T: 'static>(
    window_key: &str,
    window: &mut Window,
    cx: &mut App,
    make: impl FnOnce(&mut Window, &mut Context<T>) -> T,
) -> Entity<T> {
    let slot = PerWindow::<Option<Entity<T>>>::of(window_key, cx, |_| None);
    if let Some(held) = slot.read(cx) {
        return held.clone();
    }
    let made = cx.new(|cx| make(window, cx));
    slot.update(cx, |slot, _| *slot = Some(made.clone()));
    made
}

/// `of(window_key, cx)` for a type one default entity per window holds.
#[macro_export]
macro_rules! window_default {
    () => {
        pub(crate) fn of(window_key: &str, cx: &mut ::gpui::App) -> ::gpui::Entity<Self> {
            $crate::per_window::PerWindow::of(window_key, cx, |_| Self::default())
        }
    };
}

/// Drops every type's entity of a closed window.
pub fn forget_window(window_key: &str, cx: &mut App) {
    let forgetters = cx
        .try_global::<Forgetters>()
        .map(|all| all.0.clone())
        .unwrap_or_default();
    for forget in forgetters {
        forget(window_key, cx);
    }
}
