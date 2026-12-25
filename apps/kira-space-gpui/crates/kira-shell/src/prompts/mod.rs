//! The prompts this window was picked to show. The backend routes each one to a window; this host
//! shows the oldest (or the revealed one), holds it back while the user types, and lets
//! Shift+Escape hide it here.

mod git_credential;
mod pairing;
mod prepared;
mod typing;
mod update;
mod work;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window, deferred, div,
};
use kira_core::slices::{Contributions, PromptFactory, RoutedPrompt, SliceWindow};
use kira_core::terminals::store::TerminalStore;
use kira_core::text::t;
use kira_core::view::corner::{Corner, CornerSlot};
use kira_core::view::layers::{LayerSlot, LayerStack, follow};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::hub;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, numbers};
use kira_wire::bridge::PROMPTS_SERVICE_LIST;
use kira_wire::channels::{PROMPTS_CHANGED, PROMPTS_REVEAL};
use kira_wire::prompts::{Kind, Routed};

pub(crate) use kira_core::view::chord::chorded;
pub(crate) use prepared::open_script as open_prepared_script;
pub(crate) use typing::{Typing, toast};

use crate::approvals::Approvals;
use crate::config_sync;

fn supported(kind: &Kind, cx: &App) -> bool {
    contributed(kind, cx).is_some()
        || [
            Kind::GIT_CREDENTIAL,
            Kind::MOBILE_PAIRING,
            Kind::QUIT,
            Kind::STOP_WORK,
            Kind::UPDATE,
        ]
        .contains(kind)
}

/// The dialog a slice states for `kind`.
fn contributed(kind: &Kind, cx: &App) -> Option<PromptFactory> {
    let prompts = &cx.try_global::<Contributions>()?.prompts;
    prompts
        .iter()
        .find(|(of, _)| of == kind)
        .map(|(_, view)| view.clone())
}

/// The user's own act: never deferred.
fn own(kind: &Kind) -> bool {
    [Kind::QUIT, Kind::STOP_WORK].contains(kind)
}

pub(crate) struct PromptHost {
    window_key: String,
    list: Hydrated<Vec<Routed>>,
    hidden: Vec<String>,
    revealed: Option<String>,
    typing: Typing,
    window: SliceWindow,
    prepared: prepared::Prepared,
    /// The approvals dialog and toast of this window.
    approvals: Entity<Approvals>,
    shared_config: Entity<config_sync::ToastHost>,
    /// The open prompt's id and view.
    open: Option<(String, AnyView)>,
    /// Prompts waiting behind the open one.
    more: Rc<Cell<usize>>,
    /// This window's dialog layer, held while a prompt or the approvals dialog shows.
    layer: LayerSlot,
    layers: Option<Entity<LayerStack>>,
    corner: Entity<Corner>,
    /// Whether that layer is the top one; the open dialog reads it each draw.
    top: Rc<Cell<bool>>,
    /// The open view draws a dialog of its own (the update one has its own layer).
    stacks: bool,
    /// The waiting head: its title and how many wait behind it.
    deferred: Option<(String, usize)>,
    _subscriptions: Vec<Subscription>,
}

impl PromptHost {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = hydrate(PROMPTS_CHANGED, PROMPTS_SERVICE_LIST, [], cx);
        let typing = Typing::new(window, cx);
        let approvals = cx.new(|cx| Approvals::new(win, window, cx));
        let shared_config = cx.new(|cx| config_sync::ToastHost::new(win, cx));
        let pushed = cx.weak_entity();
        let layers = OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.layers);
        let corner = Corner::of(window, cx);
        let terminals = TerminalStore::shared(cx);
        let mut subscriptions = vec![
            // A prepared script waits for the shell's start folder.
            cx.observe(&terminals, |_, _, cx| cx.notify()),
            cx.observe(&approvals, |_, _, cx| cx.notify()),
            cx.observe(&shared_config, |_, _, cx| cx.notify()),
            cx.observe(&corner, |_, _, cx| cx.notify()),
            list.observe(cx),
            list.on_change(cx, |this, cx| this.prune(cx)),
            hub::subscribe(PROMPTS_REVEAL, cx, move |push, cx| {
                let Ok(event) = push.payload else { return };
                pushed.update(cx, |this, cx| this.reveal(event.id, cx)).ok();
            }),
        ];
        subscriptions.extend(layers.as_ref().map(|layers| follow(layers, cx)));
        Self {
            window_key: win.key.clone(),
            list,
            hidden: Vec::new(),
            revealed: None,
            typing,
            window: win.clone(),
            prepared: prepared::Prepared::default(),
            approvals,
            shared_config,
            open: None,
            more: Rc::default(),
            layer: LayerSlot::default(),
            layers,
            corner,
            top: Rc::default(),
            stacks: false,
            deferred: None,
            _subscriptions: subscriptions,
        }
    }

    fn entries<'a>(&'a self, cx: &'a App) -> &'a [Routed] {
        self.list.state(cx).value.as_deref().unwrap_or_default()
    }

    fn prune(&mut self, cx: &mut Context<Self>) {
        let entries = self.list.state(cx).value.as_deref().unwrap_or_default();
        self.prepared.retain(entries);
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
                p.target == self.window_key
                    && supported(&p.kind, cx)
                    && !self.hidden.contains(&p.id)
            })
            .cloned()
            .collect();
        visible.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| natural_cmp(&a.id, &b.id))
        });
        let more = visible.len().saturating_sub(1);
        self.more.set(more);
        let head = visible
            .iter()
            .find(|p| Some(&p.id) == self.revealed.as_ref())
            .or_else(|| visible.first())
            .cloned();
        let gated = head.as_ref().filter(|p| !own(&p.kind));
        let ready = self.typing.ready(gated.map(|p| p.id.as_str()), window, cx);
        self.open_prepared(window, cx);

        let Some(head) = head else {
            self.open = None;
            self.deferred = None;
            return;
        };
        if !own(&head.kind) && !ready {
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
        self.stacks = head.kind != Kind::UPDATE;
        let top = self.top.clone();
        let view: AnyView = if let Some(view) = contributed(&head.kind, cx) {
            let routed = RoutedPrompt {
                prompt: head,
                top,
                hide: Rc::new(hide),
                more: self.more.clone(),
            };
            view(routed, window, cx)
        } else if head.kind == Kind::GIT_CREDENTIAL {
            let more = self.more.clone();
            cx.new(|cx| {
                git_credential::CredentialPrompt::new(head.r#ref, more, top, hide, window, cx)
            })
            .into()
        } else if head.kind == Kind::MOBILE_PAIRING {
            cx.new(|cx| pairing::PairingDialog::new(head.r#ref, top, hide, cx))
                .into()
        } else if head.kind == Kind::UPDATE {
            cx.new(|cx| update::UpdatePrompt::new(window, cx)).into()
        } else if head.kind == Kind::QUIT {
            cx.new(|cx| work::QuitPrompt::new(top, cx)).into()
        } else {
            cx.new(|cx| work::StopWorkPrompt::new(head.r#ref, top, cx))
                .into()
        };
        self.open = Some((id, view));
    }

    fn toast(&self, title: &str, more: usize, cx: &mut Context<Self>) -> AnyElement {
        let muted = |value: String| {
            div()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(value))
        };
        let mut words = vec![
            mark(
                "prompts-toast-title",
                div().truncate().child(text(title.to_owned())),
            )
            .into_any_element(),
        ];
        if more > 0 {
            let more = t(cx, common::MORE_WAITING_STATUS, &[("count", more.into())]);
            words.push(mark("prompts-toast-more", muted(more)).into_any_element());
        }
        let typing = muted(t(cx, workbench::PROMPTS_TOAST_TYPING_STATUS, &[]));
        words.push(mark("prompts-toast-typing", typing).into_any_element());
        toast(
            "prompts-toast",
            words,
            "prompts-toast-show",
            cx,
            |this, cx| {
                this.typing.gated.force();
                cx.notify();
            },
        )
    }
}

impl Render for PromptHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        let layers = self.layers.as_ref();
        let top = layers.is_none_or(|layers| self.layer.is_top(layers, cx));
        self.top.set(top);
        let approvals = self.approvals.update(cx, |approvals, cx| {
            // Another prompt on screen stands the approvals dialog down to its toast.
            approvals.surface(self.open.is_some(), top, window, cx)
        });
        let shown = self.open.is_some() && self.stacks || approvals.dialog.is_some();
        if let Some(layers) = self.layers.clone() {
            // The stack is another entity: it moves after this draw.
            cx.defer_in(window, move |this, window, cx| {
                this.layer.sync(shown, &layers, window, cx);
            });
        }
        let waiting = self.deferred.clone();
        // Fills the window: a dialog's scrim and the toasts are placed against it.
        let mut host = div().absolute().inset_0();
        if let Some((_, view)) = &self.open {
            host = host.child(view.clone());
        }
        let chips = approvals
            .toast
            .into_iter()
            .chain(waiting.map(|(title, more)| self.toast(&title, more, cx)));
        let mut chips: Vec<AnyElement> = chips.collect();
        chips.extend(self.shared_config.update(cx, |host, cx| host.chip(cx)));
        let shown = !chips.is_empty();
        let column = Corner::block(&self.corner, CornerSlot::Prompts, chips, cx);
        // Above a dialog's scrim, as each chip stays its own surface.
        let column = if shown {
            mark("corner-stack", column).into_any_element()
        } else {
            column.into_any_element()
        };
        host.children(approvals.dialog)
            .child(deferred(column).priority(numbers::Z_POPOVER as usize))
    }
}
