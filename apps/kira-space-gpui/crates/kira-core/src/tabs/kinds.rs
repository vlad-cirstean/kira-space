//! The seven tab kinds of the space app. The database and API kinds come from their own slices.

use std::rc::Rc;

use gpui::{App, SharedString, Subscription};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_wire::Json;
use kira_wire::model::TabRecord;

use super::state::{
    LocalFileState, RepoDiffState, RepoFileState, RepoGraphState, RepoMultiDiffState,
    ScriptRunState, TabState, TerminalState, to_json,
};
use super::{Redraw, TabBadge, TabIcon, TabKind};
use crate::runs::state_label;
use crate::terminals::Status;
use crate::text::t as translate;

pub const REPO_GRAPH: &str = "repo-graph";
pub const REPO_FILE: &str = "repo-file";
pub const LOCAL_FILE: &str = "local-file";
pub const REPO_DIFF: &str = "repo-diff";
pub const REPO_MULTI_DIFF: &str = "repo-multi-diff";
pub const TERMINAL: &str = "terminal";
pub const SCRIPT_RUN: &str = "script-run";

/// The kinds, in the order the web lists them.
pub const SPACE_KINDS: [&str; 7] = [
    REPO_GRAPH,
    REPO_FILE,
    LOCAL_FILE,
    REPO_DIFF,
    REPO_MULTI_DIFF,
    TERMINAL,
    SCRIPT_RUN,
];

/// Where a smart script run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Done,
    Failed,
    /// It needs the user.
    Blocked,
    Waiting,
}

impl RunState {
    /// From `Run::state`; `None` for a cancelled or skipped run.
    pub fn of(state: &str) -> Option<Self> {
        [
            Self::Running,
            Self::Done,
            Self::Failed,
            Self::Blocked,
            Self::Waiting,
        ]
        .into_iter()
        .find(|s| s.name() == state)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Waiting => "waiting",
        }
    }
}

/// What the kinds need from the rest of the app. A store frees resources by asking every kind
/// about every closed id, so `drop_file` and `drop_terminal` must ignore an id they do not know.
pub trait SpaceTabHooks {
    /// A repository's name, for its graph tab.
    fn repo_name(&self, repo_id: &str, cx: &App) -> Option<SharedString>;

    /// The stored colour name of a repository, for the rail of its tabs.
    fn repo_colour(&self, repo_id: &str, cx: &App) -> Option<SharedString>;

    /// The status and exit code of a terminal tab's session.
    fn session_status(&self, tab_id: &str, cx: &App) -> Option<(Status, Option<i64>)>;

    /// The state of a smart script run, from the live run list.
    fn run_state(&self, run_id: &str, cx: &App) -> Option<RunState>;

    /// Observes what the methods above and [`SpaceTabHooks::file_dirty`] read, calling `redraw`
    /// on each change. Once per tab strip.
    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription>;

    /// True while a file tab holds an unsaved edit buffer.
    fn file_dirty(&self, tab_id: &str, cx: &App) -> bool;

    /// Disposes the editor and the cached model of a closed file or diff tab.
    fn drop_file(&self, tab_id: &str, cx: &mut App);

    /// Ends the terminal of a closed tab.
    fn drop_terminal(&self, tab_id: &str, cx: &mut App);
}

/// One space kind.
pub struct SpaceKind {
    kind: &'static str,
    hooks: Rc<dyn SpaceTabHooks>,
}

impl SpaceKind {
    /// Every space kind, ready to register with a store.
    pub fn all(hooks: Rc<dyn SpaceTabHooks>) -> Vec<Rc<dyn TabKind>> {
        SPACE_KINDS
            .iter()
            .map(|kind| {
                Rc::new(Self {
                    kind,
                    hooks: hooks.clone(),
                }) as Rc<dyn TabKind>
            })
            .collect()
    }
}

fn say(message: Message, cx: &App) -> SharedString {
    translate(cx, message, &[]).into()
}

fn text<'a>(state: &'a Json, key: &str) -> Option<&'a str> {
    state.get(key).and_then(Json::as_str)
}

fn basename(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// A repo-file `path` is repo-relative, so the title is its last segment, with the revision of a
/// file shown at one.
fn file_title(tab: &TabRecord) -> String {
    let base = basename(&tab.path);
    match text(&tab.state, "rev").filter(|_| tab.kind == REPO_FILE) {
        Some(rev) => format!("{base} ({})", short_sha(rev)),
        None => base.to_owned(),
    }
}

fn diff_title(tab: &TabRecord) -> String {
    let side = |rev: &str, label: &str| {
        text(&tab.state, label).map_or_else(|| short_sha(rev), str::to_owned)
    };
    match (text(&tab.state, "left"), text(&tab.state, "right")) {
        (Some(left), Some(right)) => format!(
            "{} ({} \u{2194} {})",
            file_title(tab),
            side(left, "leftLabel"),
            side(right, "rightLabel")
        ),
        _ => format!("{} (Working Tree)", file_title(tab)),
    }
}

fn multi_diff_title(tab: &TabRecord) -> String {
    let count = tab
        .state
        .get("files")
        .and_then(Json::as_array)
        .map_or(0, Vec::len);
    format!(
        "{} \u{2194} {} ({count} file{})",
        text(&tab.state, "leftLabel").unwrap_or_default(),
        text(&tab.state, "rightLabel").unwrap_or_default(),
        if count == 1 { "" } else { "s" }
    )
}

fn own_label(tab: &TabRecord) -> Option<SharedString> {
    text(&tab.state, "label")
        .filter(|label| !label.is_empty())
        .map(|label| label.to_owned().into())
}

impl TabKind for SpaceKind {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        match self.kind {
            REPO_GRAPH => RepoGraphState::parse(stored),
            REPO_FILE => RepoFileState::parse(stored),
            LOCAL_FILE => LocalFileState::parse(stored),
            REPO_DIFF => RepoDiffState::parse(stored),
            REPO_MULTI_DIFF => RepoMultiDiffState::parse(stored),
            TERMINAL => TerminalState::parse(stored),
            _ => ScriptRunState::parse(stored),
        }
    }

    fn default_state(&self) -> Json {
        match self.kind {
            REPO_GRAPH => to_json(&RepoGraphState::default()),
            REPO_FILE => to_json(&RepoFileState::default()),
            LOCAL_FILE => to_json(&LocalFileState::default()),
            REPO_DIFF => to_json(&RepoDiffState::default()),
            REPO_MULTI_DIFF => to_json(&RepoMultiDiffState::default()),
            TERMINAL => to_json(&TerminalState::default()),
            _ => to_json(&ScriptRunState::default()),
        }
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        match self.kind {
            REPO_GRAPH => self.default_state(),
            TERMINAL => {
                let mut state = tab.state.clone();
                if let Some(fields) = state.as_object_mut() {
                    fields.insert("launchToken".into(), "".into());
                    fields.insert("prepared".into(), "".into());
                }
                state
            }
            _ => tab.state.clone(),
        }
    }

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString {
        match self.kind {
            REPO_GRAPH => tab
                .workspace_id
                .as_deref()
                .and_then(|repo| self.hooks.repo_name(repo, cx))
                .unwrap_or_else(|| say(common::GRAPH_LABEL, cx)),
            REPO_DIFF => diff_title(tab).into(),
            REPO_MULTI_DIFF => multi_diff_title(tab).into(),
            TERMINAL => own_label(tab).unwrap_or_else(|| {
                match basename(text(&tab.state, "cwd").unwrap_or_default()) {
                    "" => say(common::MODULE_TERMINAL_LABEL, cx),
                    name => name.to_owned().into(),
                }
            }),
            SCRIPT_RUN => own_label(tab).unwrap_or_else(|| say(common::SMART_SCRIPT_LABEL, cx)),
            _ => file_title(tab).into(),
        }
    }

    fn icon(&self, tab: &TabRecord, _cx: &App) -> TabIcon {
        match self.kind {
            REPO_GRAPH => TabIcon::Named("source-control".into()),
            REPO_FILE | LOCAL_FILE => TabIcon::File(tab.path.clone().into()),
            REPO_DIFF => TabIcon::Named("git-compare".into()),
            REPO_MULTI_DIFF => TabIcon::Named("diff-multiple".into()),
            // `terminal` is the console kind's glyph.
            TERMINAL => TabIcon::Named("terminal-bash".into()),
            _ => TabIcon::Named("sparkle".into()),
        }
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        match self.kind {
            REPO_GRAPH | REPO_FILE | REPO_DIFF | REPO_MULTI_DIFF => tab
                .workspace_id
                .as_deref()
                .and_then(|repo| self.hooks.repo_colour(repo, cx)),
            TERMINAL => text(&tab.state, "color").map(|c| c.to_owned().into()),
            _ => None,
        }
        .filter(|colour| colour != "none")
    }

    fn badge(&self, tab: &TabRecord, cx: &App) -> Option<TabBadge> {
        let (icon, tooltip) = match self.kind {
            // Only a script's terminal reports how it ends.
            TERMINAL if text(&tab.state, "launchKind") == Some("script") => {
                match self.hooks.session_status(&tab.id, cx)? {
                    (Status::Starting | Status::Running, _) => {
                        ("loading", common::STATE_RUNNING_STATUS)
                    }
                    (Status::Failed, _) => ("error", common::STATE_FAILED_STATUS),
                    (Status::Exited, code) if code.unwrap_or(0) != 0 => {
                        ("error", common::STATE_FAILED_STATUS)
                    }
                    (Status::Exited, _) => ("check", common::STATE_SUCCEEDED_STATUS),
                }
            }
            SCRIPT_RUN => {
                let state = self.hooks.run_state(text(&tab.state, "runId")?, cx)?;
                let icon = match state {
                    RunState::Running => "loading",
                    RunState::Done => "check",
                    RunState::Failed => "error",
                    RunState::Blocked => "warning",
                    RunState::Waiting => "bell",
                };
                (icon, state_label(state.name()))
            }
            REPO_FILE | LOCAL_FILE if self.hooks.file_dirty(&tab.id, cx) => {
                ("circle-filled", common::STATE_UNSAVED_CHANGES_STATUS)
            }
            _ => return None,
        };
        Some(TabBadge {
            icon: icon.into(),
            tooltip: say(tooltip, cx),
        })
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        // One of the seven asks: they share the hooks.
        match self.kind {
            REPO_GRAPH => self.hooks.watch(redraw, cx),
            _ => Vec::new(),
        }
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        matches!(self.kind, REPO_FILE | LOCAL_FILE) && self.hooks.file_dirty(tab_id, cx)
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        match self.kind {
            REPO_FILE | LOCAL_FILE | REPO_DIFF | REPO_MULTI_DIFF => {
                self.hooks.drop_file(tab_id, cx);
            }
            TERMINAL => self.hooks.drop_terminal(tab_id, cx),
            _ => {}
        }
    }

    fn persisted(&self, _tab: &TabRecord) -> bool {
        !matches!(self.kind, TERMINAL | SCRIPT_RUN)
    }

    fn pinned(&self) -> bool {
        self.kind == REPO_GRAPH
    }

    fn keep_mounted(&self) -> bool {
        self.kind == REPO_GRAPH
    }
}
