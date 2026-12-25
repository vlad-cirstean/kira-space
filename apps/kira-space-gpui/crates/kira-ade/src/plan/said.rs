//! What a task's agents are doing and said last, as its card shows it.

use gpui::{AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _, div, px};
use kira_ade_state::task_sessions::{TaskSessionState, TaskSessions};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::row;
use kira_ui::scale::{Dot, Height, IconSize, Leading, SAID_H, Space};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};

use super::PlanView;
use super::model::Card;

impl PlanView {
    /// The lead slot's indicator; a press selects the task.
    pub(super) fn sessions_indicator(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let task_id = card.task_id.clone();
        sessions_button(
            "ade-card-sessions",
            &card.task_id,
            card.sessions,
            false,
            IconSize::Md,
            cx,
        )
        .on_press(move |_, cx| {
            view.update(cx, |this, cx| this.open_sessions(&task_id, cx));
        })
        .into_any_element()
    }
}

/// The sessions glyph as a button; `opens_one` when its press opens one session. `key` keeps
/// the buttons of several rows apart.
pub(super) fn sessions_button(
    testid: &'static str,
    key: &str,
    sessions: TaskSessions,
    opens_one: bool,
    size: IconSize,
    cx: &App,
) -> ActionButton {
    let TaskSessions { state, count } = sessions;
    let tip = tip(sessions, cx);
    let hint = match state {
        TaskSessionState::Input => space::ADE_PLAN_CARD_SESSIONS_ANSWER_TOOLTIP,
        TaskSessionState::Unseen => space::ADE_PLAN_CARD_SESSIONS_RESULT_TOOLTIP,
        _ if opens_one => space::ADE_PLAN_CARD_SESSIONS_OPEN_ONE_TOOLTIP,
        _ => space::ADE_PLAN_CARD_SESSIONS_LIST_TOOLTIP,
    };
    let counted = count > 1 && matches!(state, TaskSessionState::Running | TaskSessionState::Open);
    let content = row(Space::S1)
        .justify_center()
        .tall(Height::Control)
        .min_w(Height::Control.px())
        .pad_x(Space::S2)
        .child(glyph(state, size))
        .when_counted(counted, count);
    action_button(testid)
        .focus_key(format!("{testid}-{key}"))
        .content(content)
        .name(tip.clone())
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Inline)
        .data("sessions", state.name())
        .tooltip(tooltip_card(tip).hint(t(cx, hint, &[])))
}

trait Counted: gpui::ParentElement + Sized {
    fn when_counted(self, counted: bool, count: usize) -> Self {
        if counted {
            self.child(mark(
                "task-sessions-count",
                div().child(text(count.to_string())),
            ))
        } else {
            self
        }
    }
}

impl Counted for gpui::Div {}

fn tip(sessions: TaskSessions, cx: &App) -> String {
    let message = match sessions.state {
        TaskSessionState::Input => space::ADE_PLAN_CARD_SESSIONS_INPUT_TOOLTIP,
        TaskSessionState::Running => space::ADE_PLAN_CARD_SESSIONS_RUNNING_TOOLTIP,
        TaskSessionState::Unseen => space::ADE_PLAN_CARD_SESSIONS_UNSEEN_TOOLTIP,
        TaskSessionState::Open => space::ADE_PLAN_CARD_SESSIONS_OPEN_TOOLTIP,
        TaskSessionState::None => space::ADE_PLAN_CARD_SESSIONS_NONE_TOOLTIP,
    };
    t(cx, message, &[("count", Arg::Count(sessions.count as i64))])
}

/// `!` needs input, a dot working or unseen, a check open and idle, a ring with no agent.
fn glyph(state: TaskSessionState, size: IconSize) -> impl IntoElement {
    let dot = |colour: gpui::Hsla| div().size(Dot::Md.px()).rounded_full().bg(colour);
    let (name, drawn) = match state {
        TaskSessionState::Input => (
            "input",
            div()
                .size(Dot::Lg.px())
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(colours::WARN.hsla())
                .text_color(colours::BG_CHROME.hsla())
                .child(text("!"))
                .into_any_element(),
        ),
        TaskSessionState::Running => ("working", dot(colours::OK.hsla()).into_any_element()),
        TaskSessionState::Unseen => (
            "unseen",
            dot(colours::INFO.hsla())
                .framed()
                .border_color(colours::INFO.hsla())
                .into_any_element(),
        ),
        TaskSessionState::Open => (
            "check",
            div()
                .text_color(colours::OK.hsla())
                .child(icon("check").sized(size))
                .into_any_element(),
        ),
        TaskSessionState::None => (
            "circle",
            div()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(icon("circle-large-outline").sized(size))
                .into_any_element(),
        ),
    };
    mark("ade-sessions-glyph", div().child(drawn)).data("glyph", name)
}

/// The newest reply in a box two lines tall, so no row moves as the text changes. A running agent
/// with no reply yet says so.
pub(crate) fn said_box(
    testid: &'static str,
    message: &str,
    waiting: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let shown = if !message.is_empty() {
        let label = t(cx, space::ADE_SESSION_LIST_LAST_SAID_LABEL, &[]);
        Some((format!("{label} {message}"), colours::FG))
    } else if waiting {
        let none = t(cx, space::ADE_SESSION_LIST_NO_REPLY_LABEL, &[]);
        Some((none, colours::FG_MUTED))
    } else {
        None
    };
    let empty = shown.is_none();
    let body = div()
        .min_w_0()
        .line_height(Leading::L16.px())
        .min_h(px(SAID_H))
        .line_clamp(2)
        .children(shown.map(|(words, colour)| div().text_color(colour.hsla()).child(text(words))));
    let marked = mark(testid, body);
    if empty {
        marked.data("empty", "true")
    } else {
        marked
    }
}

/// The newest reply, two lines at most.
pub(super) fn last_said(message: &str, cx: &App) -> impl IntoElement + use<> {
    let label = t(cx, space::ADE_SESSION_LIST_LAST_SAID_LABEL, &[]);
    mark(
        "ade-card-last-said",
        div()
            .pad_x(Space::S4)
            .pb(Space::S2.px())
            .line_clamp(2)
            .child(text(format!("{label} {message}"))),
    )
}
