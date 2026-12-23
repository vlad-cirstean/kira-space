//! Cleanup a closed tab's runtime state needs: view modules register once, a closing tab runs them
//! all. A kind that never loaded registers nothing.

use std::rc::Rc;

use gpui::{App, Global};

use crate::behaviour::view_state::{KeptState, tab_view_key};

type Cleanup = Rc<dyn Fn(&str, &mut App)>;

#[derive(Default)]
pub struct TabRuntime {
    cleanups: Vec<Cleanup>,
}

impl Global for TabRuntime {}

impl TabRuntime {
    pub fn register(cleanup: impl Fn(&str, &mut App) + 'static, cx: &mut App) {
        cx.default_global::<Self>().cleanups.push(Rc::new(cleanup));
    }

    /// Runs every registered cleanup for `tab_id`, then drops the view state kept for it.
    pub fn cleanup(tab_id: &str, cx: &mut App) {
        let cleanups = cx.default_global::<Self>().cleanups.clone();
        for cleanup in cleanups {
            cleanup(tab_id, cx);
        }
        if cx.has_global::<KeptState>() {
            cx.global_mut::<KeptState>()
                .drop_prefix(&tab_view_key(tab_id, ""));
        }
    }
}
