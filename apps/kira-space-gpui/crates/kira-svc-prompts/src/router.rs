//! Which window shows which popup. Owners keep their queues and answers; the router holds
//! metadata only.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::{CORE_PROMPT_GONE_BODY, PROMPT_TEST_BODY};
use kira_messages::text::backend::{
    PromptCountApprovalTitle, PromptCountGitCredentialTitle, PromptCountHandoverTitle,
    PromptCountMaskingTitle, PromptCountMcpHeldTitle, PromptCountMobilePairingTitle,
    PromptCountPreparedTitle, PromptCountScheduleTitle, PromptCountUpdateTitle, PromptOpenBody,
    PromptTestTitle,
};
use kira_service::{Ctx, ServiceError, codes};
use kira_svc_settings::SettingsService;
use kira_wire::bridge::PromptRevealEvent;
use kira_wire::channels::{PROMPTS_CHANGED, PROMPTS_REVEAL};
use kira_wire::hostcall::Notification;
use kira_wire::prompts::{Kind, Routed};

use crate::note::Notes;
use crate::pending::Pending;
use crate::windows::Windows;

/// The app's name in note texts.
pub(crate) const APP: &str = "Space";

/// Spans the macOS Space-switch animation, when a window may still read as not focused.
const RAISE_QUIET: Duration = Duration::from_secs(2);

const THREAD: &str = "kira-prompts";
const SOURCE: &str = "prompt";

/// One popup as its owner opens it.
#[derive(Clone, Debug)]
pub struct Opened {
    pub kind: Kind,
    pub reference: String,
    /// The window it came from; empty is generic (cron, MCP, phone, background git).
    pub origin: String,
    pub title: String,
    /// Milliseconds since the epoch; none is now.
    pub created_at: Option<i64>,
}

struct Entry {
    kind: Kind,
    reference: String,
    origin: String,
    title: String,
    created_at: i64,
    /// The window the popup was moved to; empty when none.
    claimed: String,
}

#[derive(Default)]
struct State {
    entries: Pending<Entry>,
    /// Kinds whose note is up.
    shown: HashSet<String>,
    raised: HashMap<String, Instant>,
}

impl State {
    /// How many of `kind` wait, and the oldest with its id.
    fn of_kind(&self, kind: &Kind) -> (usize, Option<(&str, &Entry)>) {
        let mut count = 0;
        let mut oldest: Option<(&str, &Entry)> = None;
        for (id, entry) in self.entries.entries() {
            if entry.kind != *kind {
                continue;
            }
            count += 1;
            if oldest.is_none_or(|(held, other)| (entry.created_at, id) < (other.created_at, held))
            {
                oldest = Some((id, entry));
            }
        }
        (count, oldest)
    }
}

pub struct Router {
    me: Weak<Router>,
    windows: Arc<dyn Windows>,
    notes: Arc<Notes>,
    settings: Arc<SettingsService>,
    clock: Arc<dyn Clock>,
    ctx: OnceLock<Ctx>,
    state: Mutex<State>,
}

impl Router {
    /// Keeps prompts from the start, and raises and announces nothing until [`Router::start`].
    /// Lock order is router, then the window service: that one calls [`Router::reroute`] only
    /// after it released its own lock.
    pub fn new(
        windows: Arc<dyn Windows>,
        notes: Arc<Notes>,
        settings: Arc<SettingsService>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            windows,
            notes,
            settings,
            clock,
            ctx: OnceLock::new(),
            state: Mutex::default(),
        })
    }

    pub(crate) fn start(&self, ctx: Ctx) {
        self.notes.run(&ctx);
        // A second start keeps the first context.
        self.ctx.set(ctx).ok();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// The window that shows `entry`: the claimed one, else the origin, else main, each only
    /// while registered. None queues it.
    fn target(&self, entry: &Entry) -> Option<String> {
        [&entry.claimed, &entry.origin]
            .into_iter()
            .find(|key| !key.is_empty() && self.windows.registered(key))
            .cloned()
            .or_else(|| self.windows.main())
    }

    fn list_of(&self, state: &State) -> Vec<Routed> {
        let mut out: Vec<Routed> = state
            .entries
            .entries()
            .map(|(id, entry)| Routed {
                id: id.to_owned(),
                kind: entry.kind.clone(),
                r#ref: entry.reference.clone(),
                origin: entry.origin.clone(),
                title: entry.title.clone(),
                created_at: entry.created_at,
                target: self.target(entry).unwrap_or_default(),
            })
            .collect();
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        out
    }

    /// Sends the list. Called under the state lock, which keeps lists in the order of the
    /// changes; the queue never blocks.
    fn publish(&self, state: &State) {
        if let Some(ctx) = self.ctx.get() {
            ctx.events().emit(PROMPTS_CHANGED, self.list_of(state));
        }
    }

    pub fn list(&self) -> Vec<Routed> {
        self.list_of(&self.state())
    }

    pub fn main_window(&self) -> Option<String> {
        self.windows.main()
    }

    /// Queues `prompt` under `<kind>:<reference>`. A known id is ignored.
    pub fn open(&self, prompt: Opened) {
        let settings = self.settings.current();
        let id = prompt_id(&prompt.kind, &prompt.reference);
        let mut state = self.state();
        if state.entries.get(&id).is_some() {
            return;
        }
        let entry = Entry {
            created_at: prompt
                .created_at
                .unwrap_or_else(|| self.clock.now().timestamp().as_millisecond()),
            kind: prompt.kind,
            reference: prompt.reference,
            origin: prompt.origin,
            title: prompt.title,
            claimed: String::new(),
        };
        let kind = entry.kind.clone();
        let title = entry.title.clone();
        let target = self.target(&entry);
        let focused = target
            .as_deref()
            .is_some_and(|key| self.windows.focused(key));
        state.entries.add(id, entry);
        if !focused && settings.advanced.notify_prompts {
            let (count, _) = state.of_kind(&kind);
            self.notes.show(note_for(&kind, &title, count));
            state.shown.insert(kind.0.to_string());
        }
        let raise = !focused
            && self.ctx.get().is_some()
            && kind == Kind::APPROVAL
            && settings.db_mcp.focus_on_approval
            && self.quiet_passed(&mut state, &kind);
        self.publish(&state);
        drop(state);
        if raise {
            self.raise(kind, target.unwrap_or_default());
        }
    }

    /// Whether `kind` was not raised just now, and if so notes the raise.
    fn quiet_passed(&self, state: &mut State, kind: &Kind) -> bool {
        let now = self.clock.instant();
        let passed = state
            .raised
            .get(kind.0.as_ref())
            .is_none_or(|last| now.duration_since(*last) >= RAISE_QUIET);
        if passed {
            state.raised.insert(kind.0.to_string(), now);
        }
        passed
    }

    /// Off the caller's thread: a caller of `open` may hold its own locks.
    fn raise(&self, kind: Kind, target: String) {
        let (Some(ctx), Some(router)) = (self.ctx.get(), self.me.upgrade()) else {
            return;
        };
        tracing::info!(scope = "prompt", kind = %kind.0, target, "prompt raise");
        ctx.spawn("prompt raise", async move {
            router.reveal(&kind).await;
            Ok(())
        });
    }

    /// Takes a prompt off. An unknown id is ignored.
    pub fn close(&self, kind: &Kind, reference: &str) {
        let mut state = self.state();
        if state.entries.remove(&prompt_id(kind, reference)).is_none() {
            return;
        }
        if state.shown.contains(kind.0.as_ref()) {
            let (count, oldest) = state.of_kind(kind);
            match oldest {
                Some((_, entry)) => self.notes.show(note_for(kind, &entry.title, count)),
                None => {
                    self.notes.clear(note_id(kind));
                    state.shown.remove(kind.0.as_ref());
                }
            }
        }
        self.publish(&state);
    }

    /// Moves a popup to `window_key`, for as long as that window is registered.
    pub fn claim(&self, id: &str, window_key: &str) -> Result<(), ServiceError> {
        if id.is_empty() || window_key.is_empty() {
            return Err(ServiceError::contract("id and windowKey are required"));
        }
        let mut state = self.state();
        let Some(entry) = state.entries.get_mut(id) else {
            return Err(ServiceError::text(
                codes::NOT_FOUND,
                CORE_PROMPT_GONE_BODY.text(),
            ));
        };
        window_key.clone_into(&mut entry.claimed);
        self.publish(&state);
        Ok(())
    }

    /// Sends the list again, after the windows changed.
    pub fn reroute(&self) {
        self.publish(&self.state());
    }

    /// The oldest prompt of `kind` and its window.
    fn oldest(&self, kind: &Kind) -> Option<(String, Option<String>)> {
        let state = self.state();
        let (_, oldest) = state.of_kind(kind);
        oldest.map(|(id, entry)| (id.to_owned(), self.target(entry)))
    }

    /// Shows the oldest popup of `kind` in its window, which it opens when none is: a click on
    /// the note, a raise, or a repeated quit.
    pub async fn reveal(&self, kind: &Kind) {
        let Some((mut id, target)) = self.oldest(kind) else {
            return;
        };
        let key = match target {
            Some(key) => key,
            None => {
                let Some(opened) = self.windows.reopen().await else {
                    return;
                };
                // The prompt may be gone by now.
                let Some((again, target)) = self.oldest(kind) else {
                    return;
                };
                id = again;
                target.unwrap_or(opened)
            }
        };
        self.windows.focus(&key);
        if let Some(ctx) = self.ctx.get() {
            ctx.events()
                .emit_to(&key, PROMPTS_REVEAL, PromptRevealEvent { id });
        }
    }

    /// Ends once the notes queued so far reached the host.
    pub(crate) fn notes_sent(&self) -> impl Future<Output = ()> + Send + 'static {
        self.notes.sent()
    }

    /// Posts the note that shows notes work, whatever has focus.
    pub fn send_test(&self) {
        if !self.settings.current().advanced.notify_prompts {
            return;
        }
        self.notes.show(note(
            "prompt:test".to_owned(),
            PromptTestTitle { app: &APP }.to_string(),
            PROMPT_TEST_BODY.text().to_owned(),
            "test",
        ));
    }
}

fn prompt_id(kind: &Kind, reference: &str) -> String {
    format!("{}:{reference}", kind.0)
}

fn note_id(kind: &Kind) -> String {
    format!("prompt:{}", kind.0)
}

fn note(id: String, title: String, body: String, kind: &str) -> Notification {
    Notification {
        id,
        title,
        body,
        thread: THREAD.to_owned(),
        data: [("source", SOURCE), ("kind", kind)]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .into(),
    }
}

/// The note of `kind`: the title of its one prompt, or how many wait.
fn note_for(kind: &Kind, title: &str, count: usize) -> Notification {
    let title = if count > 1 {
        count_title(kind, count).unwrap_or_else(|| title.to_owned())
    } else {
        title.to_owned()
    };
    note(
        note_id(kind),
        title,
        PromptOpenBody { app: &APP }.to_string(),
        &kind.0,
    )
}

/// None for the kinds of which only one can wait.
fn count_title(kind: &Kind, count: usize) -> Option<String> {
    let count = &count;
    Some(match kind.0.as_ref() {
        "schedule" => PromptCountScheduleTitle { count }.to_string(),
        "approval" => PromptCountApprovalTitle { count }.to_string(),
        "git-credential" => PromptCountGitCredentialTitle { count }.to_string(),
        "handover" => PromptCountHandoverTitle { count }.to_string(),
        "mobile-pairing" => PromptCountMobilePairingTitle { count }.to_string(),
        "update" => PromptCountUpdateTitle { count }.to_string(),
        "masking" => PromptCountMaskingTitle { count }.to_string(),
        "mcp-held" => PromptCountMcpHeldTitle { count }.to_string(),
        "prepared" => PromptCountPreparedTitle { count }.to_string(),
        _ => return None,
    })
}
