//! What holds a prompt back while the user types, and the toast that stands in for it.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    Styled as _, Subscription, Window,
};
use kira_core::prompts::gate::{GatedOpen, PromptGate};
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::column;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::mark;
use kira_ui::overlay::surface::Surface as _;
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;

use kira_core::view::chord::in_text_surface;

/// One surface's gate. The owner re-renders when the quiet time ends.
pub(crate) struct Typing {
    gate: Entity<PromptGate>,
    pub(crate) gated: GatedOpen,
    _subscriptions: [Subscription; 2],
}

impl Typing {
    pub(crate) fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let gate = cx.new(|_| PromptGate::default());
        let (home, fed) = (window.window_handle(), gate.clone());
        let keys = cx.observe_keystrokes(move |_, _, window, cx| {
            if window.window_handle() != home {
                return;
            }
            let text = in_text_surface(window);
            fed.update(cx, |gate, cx| {
                gate.set_focus_in_text_surface(text, cx);
                gate.note_key(text, cx);
            });
        });
        let quiet = cx.observe(&gate, |_, _, cx| cx.notify());
        Self {
            gate,
            gated: GatedOpen::default(),
            _subscriptions: [keys, quiet],
        }
    }

    /// Whether the user typed into a text surface moments ago.
    pub(crate) fn busy(&self, cx: &App) -> bool {
        self.gate.read(cx).typing(cx)
    }

    /// Follows the request now waiting; true once it may take the screen.
    pub(crate) fn ready<V>(
        &mut self,
        want: Option<&str>,
        window: &Window,
        cx: &mut Context<V>,
    ) -> bool {
        let focus = in_text_surface(window);
        self.gate
            .update(cx, |gate, cx| gate.set_focus_in_text_surface(focus, cx));
        self.gated.update(want, self.gate.read(cx).typing(cx));
        self.gated.ready()
    }
}

/// The card of a waiting request: its words, then the button that opens it.
pub(crate) fn toast<V: 'static>(
    testid: &'static str,
    words: Vec<AnyElement>,
    show: &'static str,
    cx: &mut Context<V>,
    on_show: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> AnyElement {
    let me = cx.weak_entity();
    let show = action_button(show)
        .label(t(cx, common::ACTION_SHOW_LABEL, &[]))
        .variant(ButtonVariant::Dialog)
        .size(ButtonSize::KiraLg)
        .on_press(move |_, cx| {
            me.update(cx, &on_show).ok();
        });
    let card = row(Space::S5)
        .pad_x(Space::S5)
        .pad_y(Space::S5)
        .floating_surface()
        .child(column(Space::S0).min_w_0().children(words))
        .child(show);
    mark(testid, card).into_any_element()
}
