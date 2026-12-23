//! The prompts this window was picked to show. The backend routes each one to a window; this host
//! shows the oldest (or the revealed one), holds it back while the user types, and lets
//! Shift+Escape hide it here.

mod pairing;
mod work;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use kira_core::prompts::gate::{GatedOpen, PromptGate};
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::hub;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::surface::Surface as _;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::PROMPTS_SERVICE_LIST;
use kira_wire::channels::{PROMPTS_CHANGED, PROMPTS_REVEAL};
use kira_wire::prompts::{Kind, Routed};

/// Key contexts whose focus counts as typing.
const TEXT_SURFACES: [&str; 2] = ["Input", "Terminal"];

fn supported(kind: &Kind) -> bool {
    [Kind::MOBILE_PAIRING, Kind::QUIT, Kind::STOP_WORK].contains(kind)
}

/// The user's own act: never deferred.
fn own(kind: &Kind) -> bool {
    [Kind::QUIT, Kind::STOP_WORK].contains(kind)
}

fn in_text_surface(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| TEXT_SURFACES.iter().any(|name| context.contains(name)))
}

pub(crate) struct PromptHost {
    window_key: String,
    list: Hydrated<Vec<Routed>>,
    hidden: Vec<String>,
    revealed: Option<String>,
    gate: Entity<PromptGate>,
    gated: GatedOpen,
    /// The open prompt's id and view.
    open: Option<(String, AnyView)>,
    /// The waiting head: its title and how many wait behind it.
    deferred: Option<(String, usize)>,
    _subscriptions: Vec<Subscription>,
}

impl PromptHost {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = hydrate(PROMPTS_CHANGED, PROMPTS_SERVICE_LIST, [], cx);
        let gate = cx.new(|_| PromptGate::default());
        let home = window.window_handle();
        let keys = cx.observe_keystrokes(move |this, _, window, cx| {
            if window.window_handle() != home {
                return;
            }
            let text = in_text_surface(window);
            this.gate.update(cx, |gate, cx| {
                gate.set_focus_in_text_surface(text, cx);
                gate.note_key(text, cx);
            });
        });
        let pushed = cx.weak_entity();
        let subscriptions = vec![
            keys,
            list.observe(cx),
            list.on_change(cx, |this, cx| this.prune(cx)),
            cx.observe(&gate, |_, _, cx| cx.notify()),
            hub::subscribe(PROMPTS_REVEAL, cx, move |push, cx| {
                let Ok(event) = push.payload else { return };
                pushed.update(cx, |this, cx| this.reveal(event.id, cx)).ok();
            }),
        ];
        Self {
            window_key: win.key.clone(),
            list,
            hidden: Vec::new(),
            revealed: None,
            gate,
            gated: GatedOpen::default(),
            open: None,
            deferred: None,
            _subscriptions: subscriptions,
        }
    }

    fn entries<'a>(&'a self, cx: &'a App) -> &'a [Routed] {
        self.list.state(cx).value.as_deref().unwrap_or_default()
    }

    fn prune(&mut self, cx: &mut Context<Self>) {
        let live: Vec<String> = self.entries(cx).iter().map(|p| p.id.clone()).collect();
        self.hidden.retain(|id| live.contains(id));
        if self.revealed.as_ref().is_some_and(|id| !live.contains(id)) {
            self.revealed = None;
        }
    }

    fn reveal(&mut self, id: String, cx: &mut Context<Self>) {
        self.hidden.retain(|h| h != &id);
        self.revealed = Some(id);
        cx.notify();
    }

    fn hide(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.hidden.iter().any(|h| h == id) {
            self.hidden.push(id.to_owned());
        }
        if self.revealed.as_deref() == Some(id) {
            self.revealed = None;
        }
        cx.notify();
    }

    /// Follows the head: opens its view once the user stopped typing, else names it for the toast.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut visible: Vec<Routed> = self
            .entries(cx)
            .iter()
            .filter(|p| {
                p.target == self.window_key && supported(&p.kind) && !self.hidden.contains(&p.id)
            })
            .cloned()
            .collect();
        visible.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| natural_cmp(&a.id, &b.id))
        });
        let more = visible.len().saturating_sub(1);
        let head = visible
            .iter()
            .find(|p| Some(&p.id) == self.revealed.as_ref())
            .or_else(|| visible.first())
            .cloned();
        let gated = head.as_ref().filter(|p| !own(&p.kind));
        let text_focus = in_text_surface(window);
        self.gate.update(cx, |gate, cx| {
            gate.set_focus_in_text_surface(text_focus, cx)
        });
        let typing = self.gate.read(cx).typing(cx);
        self.gated.update(gated.map(|p| p.id.as_str()), typing);

        let Some(head) = head else {
            self.open = None;
            self.deferred = None;
            return;
        };
        if !own(&head.kind) && !self.gated.ready() {
            self.open = None;
            self.deferred = Some((head.title, more));
            return;
        }
        self.deferred = None;
        if self.open.as_ref().is_some_and(|(id, _)| id == &head.id) {
            return;
        }
        let id = head.id.clone();
        let hide = {
            let (me, id) = (cx.weak_entity(), id.clone());
            move |cx: &mut App| {
                me.update(cx, |this, cx| this.hide(&id, cx)).ok();
            }
        };
        let view: AnyView = if head.kind == Kind::MOBILE_PAIRING {
            cx.new(|cx| pairing::PairingDialog::new(head.r#ref, hide, cx))
                .into()
        } else if head.kind == Kind::QUIT {
            cx.new(work::QuitPrompt::new).into()
        } else {
            cx.new(|cx| work::StopWorkPrompt::new(head.r#ref, cx))
                .into()
        };
        self.open = Some((id, view));
    }

    fn toast(&self, title: &str, more: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = |value: String| {
            div()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(value))
        };
        let mut card = div()
            .absolute()
            .right(px(lengths::S_4))
            .bottom(px(lengths::S_4))
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .py(px(lengths::S_2))
            .dialog_surface()
            .child(mark(
                "prompts-toast-title",
                div().truncate().child(text(title.to_owned())),
            ));
        if more > 0 {
            card = card.child(mark(
                "prompts-toast-more",
                muted(t(
                    cx,
                    common::MORE_WAITING_STATUS,
                    &[("count", more.into())],
                )),
            ));
        }
        let me = cx.weak_entity();
        card = card
            .child(mark(
                "prompts-toast-typing",
                muted(t(cx, workbench::PROMPTS_TOAST_TYPING_STATUS, &[])),
            ))
            .child(
                action_button("prompts-toast-show")
                    .label(t(cx, common::ACTION_SHOW_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .on_press(move |_, cx| {
                        me.update(cx, |this, cx| {
                            this.gated.force();
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        mark("prompts-toast", card)
    }
}

impl Render for PromptHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        if self.open.is_none() && self.deferred.is_none() {
            return div();
        }
        // Fills the window: a dialog's scrim and the toast are placed against it.
        let mut host = div().absolute().inset_0();
        if let Some((_, view)) = &self.open {
            host = host.child(view.clone());
        }
        if let Some((title, more)) = self.deferred.clone() {
            host = host.child(self.toast(&title, more, cx));
        }
        host
    }
}
