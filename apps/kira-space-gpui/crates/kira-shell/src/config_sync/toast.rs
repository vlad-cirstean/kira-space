//! The main window's notice of a new commit: review it or dismiss it until the next one.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, deferred, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::corner::{Corner, CornerSlot};
use kira_core::windows::WindowRole;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::surface::Surface as _;
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::{colours, lengths, numbers};
use kira_wire::bridge::{CONFIG_SYNC_SERVICE_DISMISS, ConfigSyncDismissArgs};

use super::{ConfigSync, open_review};

pub(crate) struct ToastHost {
    /// `None` outside the main window, which alone shows the toast.
    shared: Option<Entity<ConfigSync>>,
    dismissing: AsyncAction,
    corner: Entity<Corner>,
    _subscriptions: Vec<Subscription>,
}

impl ToastHost {
    pub(crate) fn new(win: &SliceWindow, window: &Window, cx: &mut Context<Self>) -> Self {
        let shared = (win.role(cx) == WindowRole::Main).then(|| ConfigSync::shared(cx));
        let corner = Corner::of(window, cx);
        let mut _subscriptions = vec![cx.observe(&corner, |_, _, cx| cx.notify())];
        _subscriptions.extend(
            shared
                .iter()
                .map(|shared| cx.observe(shared, |_, _, cx| cx.notify())),
        );
        Self {
            shared,
            dismissing: AsyncAction::default(),
            corner,
            _subscriptions,
        }
    }

    fn dismiss(&mut self, sha: String, cx: &mut Context<Self>) {
        let call = client::call(
            CONFIG_SYNC_SERVICE_DISMISS,
            (ConfigSyncDismissArgs { sha },),
            cx,
        );
        self.dismissing.run(
            cx,
            |this| &mut this.dismissing,
            move |_| call.wait(),
            |status, this, cx| {
                if let Some(shared) = &this.shared {
                    shared.update(cx, |shared, cx| shared.set(status, cx));
                }
            },
        );
    }
}

impl Render for ToastHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self
            .shared
            .as_ref()
            .and_then(|shared| shared.read(cx).status(cx))
            .filter(|status| status.show_toast);
        let Some(status) = status else {
            let empty = Corner::block(&self.corner, CornerSlot::Shared, None, cx);
            return empty.into_any_element();
        };
        let sha = status.fetched.clone();
        let count = t(
            cx,
            space::CONFIG_SYNC_TOAST_COUNT_STATUS,
            &[("count", status.changes.into())],
        );
        let review = action_button("config-sync-toast-review")
            .label(t(cx, space::CONFIG_SYNC_TOAST_REVIEW_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .on_press(|_, cx| open_review(cx));
        let dismiss_label = gpui::SharedString::from(t(cx, common::ACTION_DISMISS_LABEL, &[]));
        let me = cx.entity();
        let dismiss = action_button("config-sync-toast-dismiss")
            .icon("close")
            .name(dismiss_label.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(dismiss_label))
            .on_press(move |_, cx| {
                let sha = sha.clone();
                if !sha.is_empty() {
                    me.update(cx, |this, cx| this.dismiss(sha, cx));
                }
            });
        let words = div()
            .flex()
            .flex_col()
            .child(text(t(cx, space::CONFIG_SYNC_TOAST_TITLE_STATUS, &[])))
            .child(mark(
                "config-sync-toast-count",
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(count)),
            ));
        let card = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .p(px(lengths::S_3))
            .floating_surface()
            .occlude()
            .child(words)
            .child(review)
            .child(dismiss);
        let chip = mark("config-sync-toast", card)
            .role(gpui::Role::Status, "")
            .into_any_element();
        deferred(Corner::block(&self.corner, CornerSlot::Shared, [chip], cx))
            .priority(numbers::Z_POPOVER as usize)
            .into_any_element()
    }
}
