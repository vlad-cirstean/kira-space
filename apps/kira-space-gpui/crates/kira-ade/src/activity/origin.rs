//! The jump from a row to the agent session that made it.

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::mark;

use crate::plan::PlanView;

impl PlanView {
    /// Nothing for what the user added or a session the board lists no more. `key` tells the
    /// rows' buttons apart.
    pub(crate) fn origin_session(
        &self,
        key: &str,
        task_id: &str,
        session_id: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if session_id.is_empty() || !self.sessions(cx).iter().any(|s| s.id == session_id) {
            return None;
        }
        let label = t(cx, space::ADE_DETAILS_SESSION_TOOLTIP, &[]);
        let view = cx.weak_entity();
        let (task_id, session_id) = (task_id.to_string(), session_id.to_string());
        let button = action_button(SharedString::from(format!("ade-origin-{key}")))
            .icon("terminal")
            .name(label.clone())
            .tooltip(kira_ui::overlay::tooltip_card(label))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.panel.reveal_session(&task_id, &session_id, cx);
                    cx.notify();
                })
                .ok();
            });
        Some(mark("ade-origin-session", div().flex_none().child(button)).into_any_element())
    }
}
