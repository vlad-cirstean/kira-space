//! What a chord runs. The active view registers a handler per shortcut id and drops it when it
//! goes; a chord with no handler does nothing, as on the web.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use gpui::{AnyWindowHandle, App, Global, Window, WindowId};

use crate::shortcuts::{Scope, Shortcut, ShortcutId};
use crate::view::overlays::OverlayRegistry;

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Handlers by key, the last taker holding it.
pub(crate) struct Table<K, H> {
    handlers: HashMap<K, (u64, H)>,
    next: u64,
}

impl<K, H> Default for Table<K, H> {
    fn default() -> Self {
        Self {
            handlers: HashMap::new(),
            next: 0,
        }
    }
}

pub(crate) type Shared<K, H> = Rc<RefCell<Table<K, H>>>;

/// Gives `key` to `handler` until the registration drops or another takes the key.
pub(crate) fn hold<K, H>(table: &Shared<K, H>, key: K, handler: H) -> Registration
where
    K: Copy + Eq + Hash + 'static,
    H: 'static,
{
    let token = {
        let mut table = table.borrow_mut();
        table.next += 1;
        let token = table.next;
        table.handlers.insert(key, (token, handler));
        token
    };
    let table = table.clone();
    Registration(Some(Box::new(move || {
        let mut table = table.borrow_mut();
        if table.handlers.get(&key).is_some_and(|(t, _)| *t == token) {
            table.handlers.remove(&key);
        }
    })))
}

/// A clone, so the table is free while the handler runs and may change under it.
pub(crate) fn holder<K: Eq + Hash, H: Clone>(table: &Shared<K, H>, key: &K) -> Option<H> {
    table.borrow().handlers.get(key).map(|(_, h)| h.clone())
}

/// The handlers of every window, one registry per app; a chord runs the handler of the window it
/// was pressed in.
#[derive(Clone, Default)]
pub struct Commands(Shared<(WindowId, ShortcutId), Handler>);

impl Global for Commands {}

/// A handler's hold on its key. Dropping it removes the handler, unless another took the key.
#[must_use = "dropping a registration removes the handler"]
pub struct Registration(Option<Box<dyn FnOnce()>>);

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

/// The chords of one module, held only while it is the shown one.
#[derive(Default)]
pub struct ModuleChords(Vec<Registration>);

impl ModuleChords {
    /// Registers when the module is shown and holds nothing, releases when it is not.
    pub fn hold(&mut self, shown: bool, register: impl FnOnce() -> Vec<Registration>) {
        if !shown {
            self.0.clear();
        } else if self.0.is_empty() {
            self.0 = register();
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
            let handled = cx.active_window().is_some_and(|window| {
                // The submit chord saves a pane; under an overlay the key is the overlay's.
                let covered = action.id == ShortcutId::FormSubmit
                    && OverlayRegistry::of(window.window_id(), cx)
                        .is_some_and(|o| o.layers.read(cx).covers_page());
                !covered && Self::run(window, action.id, cx)
            });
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
        let key = (window.window_handle().window_id(), id);
        hold(&cx.global::<Self>().0, key, Rc::new(handler))
    }

    /// The form save chord, running `save` on the view that asks.
    pub fn on_save<V: 'static>(
        window: &Window,
        cx: &gpui::Context<V>,
        save: fn(&mut V, &mut gpui::Context<V>),
    ) -> Registration {
        let view = cx.weak_entity();
        let handler = move |_: &mut Window, cx: &mut App| {
            view.update(cx, save).ok();
        };
        Self::register(window, ShortcutId::FormSave, handler, cx)
    }

    /// Frees the view chords of `window`: a view takes them as it draws, so the one now drawn
    /// takes them again and a hidden one holds none.
    pub(crate) fn release_view(window: &Window, cx: &App) {
        let Some(commands) = cx.try_global::<Self>() else {
            return;
        };
        let window = window.window_handle().window_id();
        commands
            .0
            .borrow_mut()
            .handlers
            .retain(|(at, id), _| *at != window || id.binding().scope != Scope::View);
    }

    /// Runs the handler of `id` in `window` once the current update ended, since the window may
    /// be borrowed by the dispatch; `false` when none is registered.
    pub fn run(window: AnyWindowHandle, id: ShortcutId, cx: &mut App) -> bool {
        let handler = holder(&cx.global::<Self>().0, &(window.window_id(), id));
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
        TestAppContext, Window, WindowHandle, div,
    };

    use super::Commands;
    use crate::shortcuts::{self, ShortcutId};

    #[gpui::test]
    fn a_chord_runs_the_handler_of_its_own_window(cx: &mut TestAppContext) {
        let a = cx.add_window(|_, _| Empty);
        let b = cx.add_window(|_, _| Empty);
        cx.update(Commands::install);
        let hits = Rc::new(Cell::new((0, 0)));
        let register = |at: WindowHandle<Empty>, second: bool, cx: &mut TestAppContext| {
            at.update(cx, |_, window, cx| {
                let hits = hits.clone();
                Commands::register(
                    window,
                    ShortcutId::ViewRefresh,
                    move |_, _| {
                        let (x, y) = hits.get();
                        hits.set(if second { (x, y + 1) } else { (x + 1, y) });
                    },
                    cx,
                )
            })
            .unwrap()
        };
        let first = register(a, false, cx);
        let second = register(b, true, cx);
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
