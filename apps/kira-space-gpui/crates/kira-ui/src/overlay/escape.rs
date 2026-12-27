//! Escape that nothing took, as a web page's `document` listener hears it. The listener lives only
//! while the element is drawn, so a hidden view never acts.

use gpui::{
    App, Context, ElementId, Empty, IntoElement, RenderOnce, SharedString, Subscription, Window,
};

use super::Callback;

/// Runs `on_escape` for a plain Escape that no handler and no action consumed.
#[derive(IntoElement)]
pub struct WindowEscape {
    key: SharedString,
    on_escape: Callback,
}

pub fn window_escape(
    key: impl Into<SharedString>,
    on_escape: impl Fn(&mut Window, &mut App) + 'static,
) -> WindowEscape {
    WindowEscape {
        key: key.into(),
        on_escape: std::rc::Rc::new(on_escape),
    }
}

struct Listener {
    on_escape: Callback,
    _keys: Subscription,
}

impl RenderOnce for WindowEscape {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let first = self.on_escape.clone();
        let listener = window.use_keyed_state(
            ElementId::Name(self.key),
            cx,
            |window, cx: &mut Context<Listener>| {
                let home = window.window_handle();
                let keys = cx.observe_keystrokes(move |this: &mut Listener, event, window, cx| {
                    let key = &event.keystroke;
                    if window.window_handle() == home
                        && key.key == "escape"
                        && !key.modifiers.modified()
                        && event.action.is_none()
                    {
                        let run = this.on_escape.clone();
                        window.defer(cx, move |window, cx| run(window, cx));
                    }
                });
                Listener {
                    on_escape: first,
                    _keys: keys,
                }
            },
        );
        listener.update(cx, |this, _| this.on_escape = self.on_escape);
        Empty
    }
}
