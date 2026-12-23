//! What a chord runs. The active view registers a handler per shortcut id and drops it when it
//! goes; a chord with no handler does nothing, as on the web.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyWindowHandle, App, Global, Window, WindowId};

use crate::shortcuts::{Shortcut, ShortcutId};

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct Registry {
    handlers: HashMap<(WindowId, ShortcutId), (u64, Handler)>,
    next: u64,
}

/// The handlers of every window, one registry per app; a chord runs the handler of the window it
/// was pressed in.
#[derive(Clone, Default)]
pub struct Commands(Rc<RefCell<Registry>>);

impl Global for Commands {}

/// A handler's hold on its id in its window. Dropping it removes the handler, unless another view
/// of that window took the id.
#[must_use = "dropping a registration removes the handler"]
pub struct Registration {
    key: (WindowId, ShortcutId),
    token: u64,
    registry: Rc<RefCell<Registry>>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut registry = self.registry.borrow_mut();
        if registry
            .handlers
            .get(&self.key)
            .is_some_and(|(token, _)| *token == self.token)
        {
            registry.handlers.remove(&self.key);
        }
    }
}

impl Commands {
    /// Sets up the registry and runs a chord's command. Once, at start, after `shortcuts::bind`.
    /// A chord the active window has no handler for goes on to the focused element, so a plain
    /// Return or Escape still reaches an input.
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
        cx.on_action(|action: &Shortcut, cx| {
            let handled = cx
                .active_window()
                .is_some_and(|window| Self::run(window, action.id, cx));
            if !handled {
                cx.propagate();
            }
        });
    }

    /// Takes `id` in `window` from whoever held it there.
    pub fn register(
        window: &Window,
        id: ShortcutId,
        handler: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Registration {
        let registry = cx.global::<Self>().0.clone();
        let key = (window.window_handle().window_id(), id);
        let token = {
            let mut registry = registry.borrow_mut();
            registry.next += 1;
            let token = registry.next;
            registry.handlers.insert(key, (token, Rc::new(handler)));
            token
        };
        Registration {
            key,
            token,
            registry,
        }
    }

    /// Runs the handler of `id` in `window` once the current update ended, since the window may
    /// be borrowed by the dispatch; `false` when none is registered.
    pub fn run(window: AnyWindowHandle, id: ShortcutId, cx: &mut App) -> bool {
        // Out of the borrow first: a handler may register or drop another.
        let handler = cx
            .global::<Self>()
            .0
            .borrow()
            .handlers
            .get(&(window.window_id(), id))
            .map(|(_, handler)| handler.clone());
        let Some(handler) = handler else {
            return false;
        };
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| handler(window, cx)).ok();
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        Context, Empty, FocusHandle, InteractiveElement as _, IntoElement, Render, Styled as _,
        TestAppContext, Window, div,
    };

    use super::Commands;
    use crate::shortcuts::{self, ShortcutId};

    #[gpui::test]
    fn a_chord_runs_the_handler_of_its_own_window(cx: &mut TestAppContext) {
        let a = cx.add_window(|_, _| Empty);
        let b = cx.add_window(|_, _| Empty);
        cx.update(Commands::install);
        let hits = Rc::new(Cell::new((0, 0)));
        let first = a
            .update(cx, |_, window, cx| {
                let hits = hits.clone();
                Commands::register(
                    window,
                    ShortcutId::ViewRefresh,
                    move |_, _| hits.set((hits.get().0 + 1, hits.get().1)),
                    cx,
                )
            })
            .unwrap();
        let second = b
            .update(cx, |_, window, cx| {
                let hits = hits.clone();
                Commands::register(
                    window,
                    ShortcutId::ViewRefresh,
                    move |_, _| hits.set((hits.get().0, hits.get().1 + 1)),
                    cx,
                )
            })
            .unwrap();
        assert!(cx.update(|cx| Commands::run(a.into(), ShortcutId::ViewRefresh, cx)));
        assert_eq!(hits.get(), (1, 0));
        // Closing window B leaves A's handler alone.
        drop(second);
        assert!(!cx.update(|cx| Commands::run(b.into(), ShortcutId::ViewRefresh, cx)));
        assert!(cx.update(|cx| Commands::run(a.into(), ShortcutId::ViewRefresh, cx)));
        assert_eq!(hits.get(), (2, 0));
        drop(first);
        assert!(!cx.update(|cx| Commands::run(a.into(), ShortcutId::ViewRefresh, cx)));
    }

    struct Field {
        focus: FocusHandle,
        keys: Rc<Cell<u32>>,
    }

    impl Render for Field {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let keys = self.keys.clone();
            let _ = cx;
            div()
                .size_full()
                .key_context("KiraForm")
                .track_focus(&self.focus)
                .on_key_down(move |_, _, _| keys.set(keys.get() + 1))
        }
    }

    #[gpui::test]
    fn a_chord_without_a_handler_reaches_the_focused_element(cx: &mut TestAppContext) {
        let keys = Rc::new(Cell::new(0));
        cx.update(|cx| {
            shortcuts::bind(cx);
            Commands::install(cx);
        });
        let seen = keys.clone();
        let window = cx.add_window(move |_, cx| Field {
            focus: cx.focus_handle(),
            keys: seen,
        });
        let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
        window
            .update(&mut visual, |field, window, cx| {
                window.focus(&field.focus, cx)
            })
            .unwrap();
        visual.simulate_keystrokes("escape");
        assert_eq!(keys.get(), 1);
    }
}
