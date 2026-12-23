//! What a chord runs. The active view registers a handler per shortcut id and drops it when it
//! goes; a chord with no handler does nothing, as on the web.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Global};

use crate::shortcuts::{Shortcut, ShortcutId};

type Handler = Rc<dyn Fn(&mut App)>;

#[derive(Default)]
struct Registry {
    handlers: HashMap<ShortcutId, (u64, Handler)>,
    next: u64,
}

#[derive(Clone, Default)]
pub struct Commands(Rc<RefCell<Registry>>);

impl Global for Commands {}

/// A handler's hold on its id. Dropping it removes the handler, unless another view took the id.
#[must_use = "dropping a registration removes the handler"]
pub struct Registration {
    id: ShortcutId,
    token: u64,
    registry: Rc<RefCell<Registry>>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut registry = self.registry.borrow_mut();
        if registry
            .handlers
            .get(&self.id)
            .is_some_and(|(token, _)| *token == self.token)
        {
            registry.handlers.remove(&self.id);
        }
    }
}

impl Commands {
    /// Sets up the registry and runs a chord's command. Once, at start, after `shortcuts::bind`.
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
        cx.on_action(|action: &Shortcut, cx| {
            Self::run(action.id, cx);
        });
    }

    /// Takes `id` from whoever held it.
    pub fn register(
        id: ShortcutId,
        handler: impl Fn(&mut App) + 'static,
        cx: &App,
    ) -> Registration {
        let registry = cx.global::<Self>().0.clone();
        let token = {
            let mut registry = registry.borrow_mut();
            registry.next += 1;
            let token = registry.next;
            registry.handlers.insert(id, (token, Rc::new(handler)));
            token
        };
        Registration {
            id,
            token,
            registry,
        }
    }

    /// Runs the handler of `id`; `false` when none is registered.
    pub fn run(id: ShortcutId, cx: &mut App) -> bool {
        // Out of the borrow first: a handler may register or drop another.
        let handler = cx
            .global::<Self>()
            .0
            .borrow()
            .handlers
            .get(&id)
            .map(|(_, handler)| handler.clone());
        match handler {
            Some(handler) => {
                handler(cx);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;

    use super::Commands;
    use crate::shortcuts::ShortcutId;

    #[gpui::test]
    fn the_newest_view_owns_the_id(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Commands::install(cx);
            let hits = Rc::new(Cell::new(0));
            assert!(!Commands::run(ShortcutId::ViewRefresh, cx));
            let first = Commands::register(
                ShortcutId::ViewRefresh,
                {
                    let hits = hits.clone();
                    move |_| hits.set(hits.get() + 1)
                },
                cx,
            );
            let second = Commands::register(
                ShortcutId::ViewRefresh,
                {
                    let hits = hits.clone();
                    move |_| hits.set(hits.get() + 10)
                },
                cx,
            );
            assert!(Commands::run(ShortcutId::ViewRefresh, cx));
            assert_eq!(hits.get(), 10);
            // The first view going away must not remove the second's handler.
            drop(first);
            assert!(Commands::run(ShortcutId::ViewRefresh, cx));
            assert_eq!(hits.get(), 20);
            drop(second);
            assert!(!Commands::run(ShortcutId::ViewRefresh, cx));
        });
    }
}
