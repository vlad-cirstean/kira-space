//! Typed requests one slice serves for another, so neither depends on the other. A slice serves a
//! request per window from `Slice::register_commands`; any view of that window asks.

use std::any::{Any, TypeId};
use std::rc::Rc;

use gpui::{AnyWindowHandle, App, Global, Window, WindowId};
use kira_i18n::messages::catalog::common;
use kira_ui::overlay::{ToastData, ToastKind};

use crate::commands::{Registration, Shared, hold, holder};
use crate::log;
use crate::text::t;
use crate::view::overlays::OverlayRegistry;

pub trait Action: 'static {
    /// Names the request in the log when nothing serves it.
    const NAME: &'static str;
}

/// Opens a console on a connection, holding `text`.
pub struct OpenConsole {
    pub connection_id: String,
    pub database: Option<String>,
    pub text: String,
}

pub struct RevealTab {
    pub tab_id: String,
}

pub struct OpenTask {
    pub task_id: String,
}

pub struct OpenRepo {
    pub repo_id: String,
}

/// Runs an operation of the log again.
pub struct RerunOperation {
    pub op_id: String,
}

/// Runs a logged command again in a console of its connection.
pub struct RerunStatements {
    pub connection_id: String,
    pub path: String,
    pub command: String,
}

impl Action for OpenConsole {
    const NAME: &'static str = "openConsole";
}
impl Action for RevealTab {
    const NAME: &'static str = "revealTab";
}
impl Action for OpenTask {
    const NAME: &'static str = "openTask";
}
impl Action for OpenRepo {
    const NAME: &'static str = "openRepo";
}
impl Action for RerunOperation {
    const NAME: &'static str = "rerunOperation";
}
impl Action for RerunStatements {
    const NAME: &'static str = "rerunStatements";
}

type Handler = Rc<dyn Fn(Box<dyn Any>, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct Actions(Shared<(WindowId, TypeId), Handler>);

impl Global for Actions {}

impl Actions {
    /// Once, at start.
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
    }

    /// Serves `A` in `window` until the registration drops.
    pub fn serve<A: Action>(
        window: &Window,
        handler: impl Fn(A, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Registration {
        let key = (window.window_handle().window_id(), TypeId::of::<A>());
        let handler: Handler = Rc::new(move |action, window, cx| {
            if let Ok(action) = action.downcast::<A>() {
                handler(*action, window, cx);
            }
        });
        hold(&cx.global::<Self>().0, key, handler)
    }

    /// Asks `window` to run `action`, once the current update ended. With nothing serving it the
    /// window says so and the call returns `false`.
    pub fn run<A: Action>(action: A, window: AnyWindowHandle, cx: &mut App) -> bool {
        let key = (window.window_id(), TypeId::of::<A>());
        let Some(handler) = holder(&cx.global::<Self>().0, &key) else {
            log::warn("actions", A::NAME, Some(&"nothing serves it"));
            if let Some(overlays) = OverlayRegistry::of(window.window_id(), cx) {
                let title = t(cx, common::STATE_FAILED_STATUS, &[]);
                overlays.toasts.update(cx, |toasts, cx| {
                    toasts.push(ToastData::new(ToastKind::Error, title), None, cx);
                });
            }
            return false;
        };
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| handler(Box::new(action), window, cx))
                .ok();
        });
        true
    }
}
