//! The phone pairing prompt: the code and origin to compare. Closing hides it; only Deny denies.
//! Mod+Enter approves, Mod+Backspace denies.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, Styled as _, Subscription, Window, div,
};
use kira_core::behaviour::decision::PendingDecision;
use kira_core::clock::Clock;
use kira_core::mobile::MobileAccess;
use kira_core::shortcuts::ShortcutId;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_wire::bridge::{
    MOBILE_ACCESS_SERVICE_APPROVE, MOBILE_ACCESS_SERVICE_DENY, MobileIdArgs, MobilePairingRequest,
};

/// Answers a pairing request.
fn answer(approve: bool, id: String, cx: &mut App) {
    let method = if approve {
        MOBILE_ACCESS_SERVICE_APPROVE
    } else {
        MOBILE_ACCESS_SERVICE_DENY
    };
    let call = client::call(method, (MobileIdArgs { id },), cx);
    kira_core::log::fire(call, "prompts", "cannot answer the pairing request", cx);
}

pub(super) struct PairingDialog {
    request_id: String,
    access: Option<Entity<MobileAccess>>,
    decision: PendingDecision,
    hide: Rc<dyn Fn(&mut App)>,
    _subscriptions: [Subscription; 3],
}

impl PairingDialog {
    pub(super) fn new(
        request_id: String,
        hide: impl Fn(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let access = Shared::<MobileAccess>::try_get(cx);
        let dialog = cx.weak_entity();
        let subscriptions = crate::settings::follow_access(cx, move |_, cx| {
            dialog.update(cx, |_, cx| cx.notify()).ok();
        });
        Self {
            request_id,
            access,
            decision: PendingDecision::default(),
            hide: Rc::new(hide),
            _subscriptions: subscriptions,
        }
    }

    fn request(&self, cx: &App) -> Option<(MobilePairingRequest, i64)> {
        let access = self.access.as_ref()?.read(cx);
        let pending = access.pending(cx)?;
        (pending.request_id == self.request_id).then(|| (pending.clone(), access.queued(cx)))
    }
}

impl Render for PairingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let request = self.request(cx);
        let now = Clock::now(cx);
        let expires = request.as_ref().and_then(|(r, _)| {
            let left = (r.expires_at_ms - now.as_millisecond()).max(0);
            now.checked_add(Duration::from_millis(left.unsigned_abs()))
                .ok()
        });
        let id = request.as_ref().map(|(r, _)| r.request_id.as_str());
        self.decision.follow(id, expires, cx);
        let Some((request, queued)) = request else {
            return div();
        };
        let mac = cfg!(target_os = "macos");
        let chord = |id: ShortcutId| id.binding().chord_for(mac).text(mac);
        let left = format::elapsed(self.decision.remaining_seconds(cx) as f64 * 1000.0);
        let name = if request.label.is_empty() {
            t(cx, space::MOBILE_PAIRING_UNNAMED_LABEL, &[])
        } else {
            request.label.clone()
        };
        let says = t(
            cx,
            space::MOBILE_PAIRING_SAYS_LABEL,
            &[("name", name.into())],
        );
        let mut origin = t(
            cx,
            space::MOBILE_PAIRING_FROM_LABEL,
            &[("address", request.remote_ip.clone().into())],
        );
        if !request.user_agent.is_empty() {
            origin = format!("{origin} ({})", request.user_agent);
        }
        let hide = self.hide.clone();
        let (approve, deny) = (request.request_id.clone(), request.request_id.clone());
        let mut view = dialog(
            "mobile-pairing-dialog",
            t(cx, space::MOBILE_PAIRING_DIALOG_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Sm)
        .prompt(true)
        .on_close(move |_, cx| hide(cx))
        .body(text(t(cx, space::MOBILE_PAIRING_INTRO_BODY, &[])))
        .body(mark(
            "mobile-pairing-code",
            div()
                .font_family("monospace")
                .child(text(request.code.clone())),
        ))
        .body(mark("mobile-pairing-label", div().child(text(says))))
        .body(mark("mobile-pairing-origin", div().child(text(origin))))
        .body(mark(
            "mobile-pairing-expires",
            div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                cx,
                common::EXPIRES_STATUS,
                &[("time", left.into())],
            ))),
        ));
        if queued > 0 {
            view = view.footer(mark(
                "mobile-pairing-queue-count",
                div().flex_1().min_w_0().truncate().child(text(t(
                    cx,
                    common::MORE_WAITING_STATUS,
                    &[("count", queued.into())],
                ))),
            ));
        }
        view = view
            .footer(
                action_button("mobile-pairing-deny")
                    .label(t(cx, common::ACTION_DENY_LABEL, &[]))
                    .shortcut(chord(ShortcutId::PromptDeny))
                    .variant(ButtonVariant::DialogDeny)
                    .size(ButtonSize::KiraLg)
                    .on_press(move |_, cx| answer(false, deny.clone(), cx)),
            )
            .footer(
                action_button("mobile-pairing-approve")
                    .label(t(cx, common::ACTION_APPROVE_LABEL, &[]))
                    .shortcut(chord(ShortcutId::FormSubmit))
                    .variant(ButtonVariant::DialogApprove)
                    .size(ButtonSize::KiraLg)
                    .on_press(move |_, cx| answer(true, approve.clone(), cx)),
            );
        let id = request.request_id;
        // The dialog's chord guard stops these until they are meant for it.
        div()
            .absolute()
            .inset_0()
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if !key.modifiers.secondary(cx) {
                    return;
                }
                match key.key.as_str() {
                    "enter" => answer(true, id.clone(), cx),
                    "backspace" => answer(false, id.clone(), cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(view)
    }
}
