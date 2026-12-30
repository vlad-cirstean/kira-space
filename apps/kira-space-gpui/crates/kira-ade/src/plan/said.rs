//! What a task's agents are doing and said last, as its card shows it.

use crate::sessions::activity_icon;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};
use kira_ade_state::activity::ActivityKind;
use kira_ade_state::task_sessions::{TaskSessionState, TaskSessions};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_markdown::{Fit, Flavour, Markdown};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_query::query::Query;
use kira_ui::controls::{
    ActionButton, ButtonSize, ButtonVariant, Tone, action_button, hint, inked, subtle, toned_icon,
};
use kira_ui::forms::field_error;
use kira_ui::overlay::tooltip::{DelayedCard as _, hover_card, tooltip_card};
use kira_ui::scale::{Height, IconSize, Leading, SAID_H, Space, Width};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{column, mark, row, text};
use kira_wire::adewire::{Session, SessionLastMessageArgs, SessionLastMessageResult};
use kira_wire::bridge;

use super::PlanView;
use super::model::Card;
use crate::activity::relative;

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
    let (name, drawn) = match state {
        TaskSessionState::Input => ("input", activity(ActivityKind::Input)),
        TaskSessionState::Running => ("working", activity(ActivityKind::Working)),
        TaskSessionState::Unseen => ("unseen", activity(ActivityKind::Unseen)),
        TaskSessionState::Open => (
            "check",
            toned_icon(Tone::Ok, "check", size).into_any_element(),
        ),
        TaskSessionState::None => (
            "circle",
            toned_icon(Tone::Muted, "circle-large-outline", size).into_any_element(),
        ),
    };
    mark("ade-sessions-glyph", div().child(drawn)).data("glyph", name)
}

fn activity(kind: ActivityKind) -> AnyElement {
    activity_icon(kind).into_any_element()
}

/// One session's newest reply, as the list carries it: an excerpt when the reply is long.
#[derive(Clone, PartialEq)]
pub(crate) struct LastSaid {
    pub(crate) session_id: String,
    pub(crate) text: String,
    pub(crate) at: i64,
}

impl LastSaid {
    pub(crate) fn of(session: &Session) -> Self {
        Self {
            session_id: session.id.clone(),
            text: session.last_message.clone(),
            at: session.last_message_at,
        }
    }

    /// The list marks a shortened reply with an ellipsis.
    fn is_shortened(&self) -> bool {
        self.text.ends_with('…')
    }
}

/// The newest reply under its label, in a box three lines tall, so no row moves as the text
/// changes. A running agent with no reply yet says so, in one line. The whole reply shows on
/// hover.
pub(crate) fn said_box(
    testid: &'static str,
    said: &LastSaid,
    waiting: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("{testid}-{}", said.session_id));
    let mut body = column(Space::S0)
        .id(id)
        .min_w_0()
        .text_scale(TextSize::Sm)
        .line_height(Leading::L16.px())
        .when(!said.text.is_empty() || !waiting, |el| el.min_h(px(SAID_H)));
    let empty = said.text.is_empty() && !waiting;
    if !said.text.is_empty() {
        let label = t(cx, space::ADE_SESSION_LIST_LAST_SAID_LABEL, &[]);
        // Two lines hold words, not the reply's blank paragraph gaps.
        let words = said.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let reply = div().clamp_lines(2).child(inked(colours::FG, words));
        body = body
            .child(mark(format!("{testid}-label"), subtle(label)))
            .child(mark(format!("{testid}-text"), reply).data("line-clamp", "2"));
        let said = said.clone();
        body = body.delayed_card(move |window, cx| open_card(&said, window, cx));
    } else if waiting {
        let none = t(cx, space::ADE_SESSION_LIST_NO_REPLY_LABEL, &[]);
        body = body.child(inked(colours::FG_MUTED, none));
    }
    let marked = mark(testid, body).data("line-clamp", "2");
    if empty {
        marked.data("empty", "true")
    } else {
        marked
    }
}

fn open_card(said: &LastSaid, window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| SaidCard::new(said, cx));
    let tall = Height::HoverCard;
    let max_height = if window.viewport_size().height / 2.0 < tall.px() {
        Height::ListTall
    } else {
        tall
    };
    hover_card(
        "ade-last-said-card",
        Width::W120,
        max_height,
        move |_, _| view.clone().into_any_element(),
    )(window, cx)
}

/// The hover card's content. It reads the whole reply only when the list holds an excerpt.
struct SaidCard {
    excerpt: String,
    at: i64,
    full: Option<Query<SessionLastMessageResult>>,
    reply: Entity<Markdown>,
    _subscription: Option<Subscription>,
}

impl SaidCard {
    fn new(said: &LastSaid, cx: &mut Context<Self>) -> Self {
        let (full, subscription) = if said.is_shortened() {
            // A reply replaced since the last hover is read again.
            client::invalidate(
                &Prefix::method(bridge::ADE_TASK_SERVICE_SESSION_LAST_MESSAGE),
                cx,
            );
            let args = SessionLastMessageArgs {
                session_id: said.session_id.clone(),
            };
            Query::watched(
                bridge::ADE_TASK_SERVICE_SESSION_LAST_MESSAGE,
                &(args,),
                Keep::Idle,
                cx,
            )
        } else {
            (None, None)
        };
        let reply =
            cx.new(|_| Markdown::new("ade-last-said", "", Flavour::Note, Fit::Content).flush());
        Self {
            excerpt: said.text.clone(),
            at: said.at,
            full,
            reply,
            _subscription: subscription,
        }
    }
}

impl Render for SaidCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.full.as_ref().map(|query| query.state(cx));
        let read = state.as_ref().and_then(|s| s.data);
        let failed = state.as_ref().and_then(|s| s.error).map(error_text);
        let cut = read.is_some_and(|r| r.cut);
        let text = read.map_or(&self.excerpt, |r| &r.text);
        let body = kira_markdown::hard_breaks(text);
        self.reply
            .update(cx, |view, cx| view.set_text(body, window, cx));
        let label = t(cx, space::ADE_SESSION_LIST_LAST_SAID_LABEL, &[]);
        let head = row(Space::S3)
            .justify_between()
            .child(subtle(label))
            .child(hint(relative(self.at, cx)));
        column(Space::S3)
            .child(head)
            .child(mark("ade-last-said-body", div().child(self.reply.clone())))
            .children(failed.map(|e| field_error("ade-last-said-error", e)))
            .children(cut.then(|| {
                let words = t(cx, space::ADE_SESSION_LIST_LAST_SAID_CUT_HINT, &[]);
                mark("ade-last-said-cut", hint(words))
            }))
    }
}

/// The newest reply under the card's rows, in the same box as everywhere else.
pub(super) fn last_said(said: &LastSaid, cx: &App) -> impl IntoElement + use<> {
    div()
        .pad_x(Space::S4)
        .pb(Space::S2.px())
        .child(said_box("ade-card-last-said", said, false, cx))
}
