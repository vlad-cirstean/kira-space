//! What the sessions of a task say about it as one.

use kira_wire::adewire::Session;

use crate::activity::{ActivityKind, activity_kind};

impl TaskSessionState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Running => "running",
            Self::Unseen => "unseen",
            Self::Open => "open",
            Self::None => "none",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskSessionState {
    Input,
    Running,
    Unseen,
    Open,
    /// No agent open.
    #[default]
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskSessions {
    pub state: TaskSessionState,
    /// Working agents in the running state, else open (live) agents.
    pub count: usize,
}

impl TaskSessions {
    /// A request held for approval asks for the user, whichever session made it.
    pub fn held(mut self, held: bool) -> Self {
        if held {
            self.state = TaskSessionState::Input;
        }
        self
    }
}

/// Input, running and unseen win in that order; else open while an agent is.
pub fn task_sessions_of<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> TaskSessions {
    let (mut live, mut working, mut input, mut unseen) = (0, 0, false, false);
    for session in sessions {
        let kind = activity_kind(session);
        unseen |= kind == ActivityKind::Unseen;
        if session.state == "running" {
            live += 1;
            input |= kind == ActivityKind::Input;
            working += usize::from(matches!(
                kind,
                ActivityKind::Working | ActivityKind::Waiting
            ));
        }
    }
    let state = if input {
        TaskSessionState::Input
    } else if working > 0 {
        TaskSessionState::Running
    } else if unseen {
        TaskSessionState::Unseen
    } else if live > 0 {
        TaskSessionState::Open
    } else {
        TaskSessionState::None
    };
    let count = if state == TaskSessionState::Running {
        working
    } else {
        live
    };
    TaskSessions { state, count }
}

/// The session the sessions glyph opens: the most recent asking, else working, else unseen, else
/// open one. Empty with none.
pub fn lead_session_of<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> &'a str {
    let mut lead: Option<(u8, &Session)> = None;
    for session in sessions {
        let kind = activity_kind(session);
        let live = session.state == "running";
        let rank = match kind {
            ActivityKind::Input if live => 3,
            ActivityKind::Working | ActivityKind::Waiting if live => 2,
            ActivityKind::Unseen => 1,
            _ if live => 0,
            _ => continue,
        };
        if lead.is_none_or(|(held, other)| {
            rank > held || (rank == held && session.last_active_at > other.last_active_at)
        }) {
            lead = Some((rank, session));
        }
    }
    lead.map_or("", |(_, session)| session.id.as_str())
}

/// The session that spoke last: the newest message, ties by recent activity.
pub fn last_said_of<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> Option<&'a Session> {
    sessions
        .into_iter()
        .filter(|s| !s.last_message.is_empty())
        .max_by_key(|s| (s.last_message_at, s.last_active_at))
}
