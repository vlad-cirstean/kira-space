//! The Main tab's agent sessions with what each said last, running ones first.

use gpui::{AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::Session;

use crate::activity::relative;
use crate::plan::PlanView;
use crate::plan::said::said_box;
use crate::sessions::{activity_icon, by_recent};
use kira_ade_state::activity::activity_kind;

/// Past this many the rest is in the Sessions tab.
const LIMIT: usize = 5;

impl PlanView {
    pub(crate) fn main_agents(&self, task_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut own = self.sessions(cx);
        own.retain(|s| s.task_id == task_id);
        if own.is_empty() {
            return None;
        }
        by_recent(&mut own);
        own.sort_by_key(|s| s.state != "running");
        let total = own.len();
        let rows: Vec<_> = own
            .iter()
            .take(LIMIT)
            .map(|session| self.main_agent(session, cx))
            .collect();
        let all = (total > LIMIT).then(|| {
            let view = cx.weak_entity();
            let task_id = task_id.to_string();
            let count = [("count", Arg::Count(total as i64))];
            let button = action_button("ade-main-sessions-all")
                .label(t(cx, space::ADE_SESSION_LIST_SHOW_ALL_LABEL, &count))
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.open_sessions(&task_id, cx))
                        .ok();
                });
            div().flex().child(button)
        });
        let heading = t(cx, space::COMMON_SESSIONS_LABEL, &[]);
        let section = div()
            .pt_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(heading)),
            )
            .child(mark(
                "ade-main-sessions",
                div().flex().flex_col().gap_0p5().children(rows),
            ))
            .children(all);
        Some(section.into_any_element())
    }

    fn main_agent(&self, session: &Session, cx: &mut Context<Self>) -> AnyElement {
        let name = self.tab_name(session, cx);
        let at = if session.last_message_at > 0 {
            session.last_message_at
        } else {
            session.last_active_at
        };
        let ago = relative(at, cx);
        let pair = [
            ("first", Arg::Text(name.clone())),
            ("second", Arg::Text(ago.clone())),
        ];
        let label = t(cx, common::COMMA_PAIR_LABEL, &pair);
        let waiting = session.state == "running";
        let content = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(activity_icon(activity_kind(session)))
                    .child(
                        mark(
                            "ade-session-name",
                            div().flex_1().min_w_0().truncate().child(text(name)),
                        )
                        .font_data(),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(ago)),
                    ),
            )
            .child(said_box(
                "ade-main-last-said",
                &session.last_message,
                waiting,
                cx,
            ));
        let view = cx.weak_entity();
        let (task_id, id) = (session.task_id.clone(), session.id.clone());
        let button = action_button(SharedString::from(format!("ade-main-open-{id}")))
            .focus_key(SharedString::from(format!("ade-main-open-{id}")))
            .content(content)
            .name(label)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Inline)
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.panel.show_session(&task_id, &id);
                    cx.notify();
                })
                .ok();
            });
        mark("ade-main-session", div().flex().flex_col().child(button))
            .data("session-id", session.id.clone())
            .into_any_element()
    }
}
