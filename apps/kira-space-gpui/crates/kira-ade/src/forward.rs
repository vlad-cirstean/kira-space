//! The offer to send the panel's edits to the agents running in the task's step.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_query::{client, client::Keep, key::Key, key::Prefix, query::Query};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, Press, action_button, alert, badge, error_alert,
    focus_for, pressable,
};
use kira_ui::overlay::tooltip_card;
use kira_ui::scale::{Extent, Space};
use kira_ui::scroll::ScrollThumbs as _;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{column, row};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{PanelForward, TaskArgs};
use kira_wire::bridge;

use crate::plan::{PlanView, watched};
use crate::text::count;

#[derive(Default)]
pub(crate) struct Forward {
    task: String,
    query: Option<(Query<PanelForward>, Subscription)>,
    preview: bool,
    sending: AsyncAction,
    dismissing: AsyncAction,
    /// The sessions that did not take the message.
    failed: String,
}

impl PlanView {
    pub(crate) fn ensure_forward(&mut self, task_id: &str, cx: &mut Context<Self>) {
        if self.panel.forward.task == task_id {
            return;
        }
        let args = TaskArgs {
            task_id: task_id.to_owned(),
        };
        let query = watched!(bridge::ADE_TASK_SERVICE_PANEL_FORWARD, &(args,), cx);
        self.panel.forward = Forward {
            task: task_id.to_owned(),
            query,
            ..Forward::default()
        };
    }

    fn send_edits(&mut self, cx: &mut Context<Self>) {
        let args = TaskArgs {
            task_id: self.panel.forward.task.clone(),
        };
        let targets = self.offer(cx).map_or_else(Vec::new, |o| o.targets);
        self.panel.forward.failed.clear();
        self.panel.forward.dismissing.reset();
        self.panel.forward.sending.run(
            cx,
            |this: &mut Self| &mut this.panel.forward.sending,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_FORWARD_PANEL_EDITS, (args,), cx);
                async move { call.await }
            },
            move |sent, this, cx| {
                refetch(cx);
                let failed: Vec<String> = sent
                    .failed
                    .iter()
                    .map(|f| {
                        let name = targets
                            .iter()
                            .find(|target| target.session_id == f.session_id)
                            .map_or(&f.session_id, |target| &target.badge);
                        format!("{name}: {}", f.error)
                    })
                    .collect();
                this.panel.forward.failed = failed.join("; ");
            },
        );
        cx.notify();
    }

    fn dismiss_edits(&mut self, cx: &mut Context<Self>) {
        let args = TaskArgs {
            task_id: self.panel.forward.task.clone(),
        };
        self.panel.forward.failed.clear();
        self.panel.forward.sending.reset();
        self.panel.forward.dismissing.run(
            cx,
            |this: &mut Self| &mut this.panel.forward.dismissing,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_DISMISS_PANEL_EDITS, (args,), cx);
                async move { call.await }
            },
            |(), _, cx| refetch(cx),
        );
        cx.notify();
    }

    fn offer(&self, cx: &Context<Self>) -> Option<PanelForward> {
        self.panel
            .forward
            .query
            .as_ref()
            .and_then(|q| q.0.state(cx).data.cloned())
    }

    pub(crate) fn forward_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let state = &self.panel.forward;
        let mut out = Vec::new();
        if let Some(offer) = self.offer(cx).filter(|offer| !offer.items.is_empty()) {
            out.push(self.forward_offer(&offer, window, cx));
        }
        if !state.failed.is_empty() {
            let words = t(
                cx,
                space::ADE_PANEL_FORWARD_FAILED_BODY,
                &[("sessions", Arg::Text(state.failed.clone()))],
            );
            let line = error_alert("ade-panel-forward-failed", Some(words));
            out.extend(line.into_iter().map(IntoElement::into_any_element));
        }
        if let Some(error) = state.sending.error().or_else(|| state.dismissing.error()) {
            let line = error_alert("ade-panel-forward-error", Some(error.to_string()));
            out.extend(line.into_iter().map(IntoElement::into_any_element));
        }
        out
    }

    fn forward_offer(
        &self,
        offer: &PanelForward,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.panel.forward;
        let pending = t(
            cx,
            space::ADE_PANEL_FORWARD_PENDING_BODY,
            &[("count", count(offer.items.len()))],
        );
        let nobody = offer.targets.is_empty();
        let send = t(
            cx,
            space::ADE_PANEL_FORWARD_SEND_LABEL,
            &[("count", count(offer.targets.len()))],
        );
        let view = cx.entity();
        let mut send = action_button("ade-panel-forward")
            .label(send)
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::Kira)
            .disabled(nobody || state.sending.pending())
            .on_press(move |_, cx| view.update(cx, Self::send_edits));
        if nobody {
            let why = t(cx, space::ADE_PANEL_FORWARD_UNREACHABLE_TOOLTIP, &[]);
            send = send.tooltip(tooltip_card(why));
        }
        let view = cx.entity();
        let dismiss = action_button("ade-panel-forward-dismiss")
            .icon("close")
            .name(t(cx, space::ADE_PANEL_FORWARD_DISCARD_TOOLTIP, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::IconSm)
            .disabled(state.dismissing.pending())
            .on_press(move |_, cx| view.update(cx, Self::dismiss_edits));
        let head = row(Space::S4)
            .child(icon("send"))
            .child(mark(
                "ade-panel-forward-text",
                div().flex_1().min_w_0().child(text(pending)),
            ))
            .child(send)
            .child(dismiss);
        let items = offer.items.iter().enumerate().map(|(at, item)| {
            badge(format!("ade-panel-forward-item-{at}")).label(item.label.clone())
        });
        let items = div().flex().flex_wrap().gap_by(Space::S2).children(items);
        let dropped = (offer.dropped > 0).then(|| {
            let words = t(cx, space::ADE_PANEL_FORWARD_DROPPED_BODY, &[]);
            mark("ade-panel-forward-dropped", div().child(text(words)))
        });
        let open = state.preview;
        let label = t(cx, space::ADE_PANEL_FORWARD_PREVIEW_LABEL, &[]);
        let focus = focus_for(&"ade-panel-forward-toggle".into(), window, cx);
        let view = cx.weak_entity();
        let press: Press = Rc::new(move |_, cx| {
            view.update(cx, |this, cx| {
                this.panel.forward.preview = !this.panel.forward.preview;
                cx.notify();
            })
            .ok();
        });
        let toggle = pressable("ade-panel-forward-toggle", &focus, false, Some(press))
            .flex()
            .flex_row()
            .items_center()
            .gap(Space::S2.px())
            .cursor_pointer()
            .child(icon(if open {
                "chevron-down"
            } else {
                "chevron-right"
            }))
            .child(text(label));
        let preview = open.then(|| {
            let body = div()
                .id("ade-panel-forward-preview-scroll")
                .max_h(Extent::H60.px())
                .overflow_y_scroll()
                .pad(Space::S4)
                .bg(colours::BG_CHROME.hsla())
                .child(text(offer.preview.clone()))
                .thumbs();
            mark("ade-panel-forward-preview", body).font_data()
        });
        let body = column(Space::S2)
            .child(head)
            .child(mark("ade-panel-forward-items", items))
            .children(dropped)
            .child(mark("ade-panel-forward-toggle", toggle).focus(&focus))
            .children(preview);
        mark(
            "ade-panel-forward-bar",
            div().child(alert(AlertVariant::Info).child(body)),
        )
        .into_any_element()
    }
}

/// Reads the offer again after a write.
fn refetch(cx: &mut gpui::App) {
    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_PANEL_FORWARD), cx);
}
