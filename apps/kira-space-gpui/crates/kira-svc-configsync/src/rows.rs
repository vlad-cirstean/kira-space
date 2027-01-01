//! The rows, diffs and results a review shows.

use std::collections::{BTreeMap, BTreeSet};

use kira_agent_texts::{decode_overrides, validate_overrides};
use kira_messages::text::backend::SpaceConfigSyncGateInvalidBody;
use kira_wire::configsync::{FileDiff, Preview, Row};

use crate::entries::{EntrySet, apply_agent_entries, apply_prompt_entries};
use crate::merge::Verdict;
use crate::modules::REPOS;
use crate::plan::Env;
use crate::repos::apply_repo_entries;

pub const ADD: &str = "add";
pub const MODIFY: &str = "modify";
pub const DELETE: &str = "delete";
pub const CONFLICT: &str = "conflict";
pub const BLOCKED: &str = "blocked";
pub const UNCHANGED: &str = "unchanged";
/// A valid shared repos file whose origin matches no local repository.
pub const UNMATCHED: &str = "unmatched";

/// The choice for a conflicted unit that takes the shared side; the default keeps local.
pub const CHOICE_SHARED: &str = "shared";

/// Conflicted row id to `mine` or `shared`.
pub type Choices = BTreeMap<String, String>;

pub fn actionable(row: &Row) -> bool {
    matches!(row.kind.as_str(), ADD | MODIFY | DELETE | CONFLICT)
}

/// The text of the gate's "not valid" message, by the first line of `error`.
pub(crate) fn invalid(error: &str) -> String {
    SpaceConfigSyncGateInvalidBody {
        message: &first_line(error),
    }
    .to_string()
}

pub(crate) fn first_line(text: &str) -> &str {
    text.trim().split('\n').next().unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct RowPlan {
    pub row: Row,
    pub verdict: Verdict,
    pub(crate) theirs_ok: bool,
}

impl RowPlan {
    pub(crate) fn new(row: Row) -> Self {
        Self {
            row,
            verdict: Verdict::None,
            theirs_ok: false,
        }
    }

    fn taken(&self, choices: &Choices) -> bool {
        match self.verdict {
            Verdict::Take => true,
            Verdict::Conflict => choices
                .get(&self.row.id)
                .is_some_and(|c| c == CHOICE_SHARED),
            Verdict::None => false,
        }
    }

    pub(crate) fn block(&mut self, problem: String) {
        self.row.kind = BLOCKED.to_owned();
        self.row.problem = problem;
        self.verdict = Verdict::None;
    }
}

/// One local file against one shared file.
#[derive(Clone, Debug, Default)]
pub struct FilePlan {
    pub module: String,
    /// The local file the unit reads and writes; empty for a repository not named yet.
    pub file: String,
    /// The shared file's name; it differs from `file` for repos only.
    pub shared: String,
    /// The merge base file under the base folder; empty for none.
    pub base_rel: String,
    pub(crate) repo_id: String,
    pub(crate) origin: String,
    /// The starting text of a new repo file.
    pub(crate) seed: Vec<u8>,
    pub(crate) keep_base: bool,
    pub entry: bool,
    pub(crate) ours: Vec<u8>,
    pub(crate) ours_ok: bool,
    pub(crate) ours_hash: String,
    pub rows: Vec<RowPlan>,
    pub(crate) theirs: Option<Vec<u8>>,
    pub(crate) ours_set: EntrySet,
    pub(crate) theirs_set: EntrySet,
    /// The merge base after a clean pull; none removes it.
    pub(crate) new_base: Option<Vec<u8>>,
}

/// What a pull of one commit would change.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub commit: String,
    pub files: Vec<FilePlan>,
    /// The repo set the plan was built for; empty when repos play no part.
    pub repo_fingerprint: String,
    /// The shared repos files this plan settles.
    pub(crate) repo_owned: BTreeSet<String>,
    /// Those deleted upstream.
    pub(crate) repo_gone: BTreeSet<String>,
    pub(crate) repo_origin: BTreeMap<String, String>,
}

impl Plan {
    pub fn rows(&self) -> Vec<Row> {
        self.files
            .iter()
            .flat_map(|file| file.rows.iter().map(|r| r.row.clone()))
            .collect()
    }

    pub fn changes(&self) -> usize {
        self.files
            .iter()
            .flat_map(|file| &file.rows)
            .filter(|r| actionable(&r.row))
            .count()
    }
}

/// What applying one file plan does to its local file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileResult {
    pub data: Vec<u8>,
    pub remove: bool,
    pub changed: bool,
    /// The merged text failed its check; the file stays as it is.
    pub blocked: Option<String>,
}

fn merged_problem(env: &Env<'_>, file: &FilePlan, text: &[u8]) -> Option<String> {
    match file.module.as_str() {
        "prompts" => match decode_overrides(text) {
            Ok(texts) => validate_overrides(&texts),
            Err(_) => Some("not a valid prompt overrides file".to_owned()),
        },
        REPOS => env.repos?.check_local(&file.file, text),
        module => env.checks.validate(module, &file.file, text),
    }
}

/// A combined file's text after the takes in `choices`; `None` when nothing applies.
pub(crate) fn merged(
    env: &Env<'_>,
    file: &FilePlan,
    choices: &Choices,
    now_ms: i64,
) -> Result<Option<Vec<u8>>, String> {
    let take: Vec<String> = file
        .rows
        .iter()
        .filter(|r| !r.row.entry.is_empty() && r.row.kind != BLOCKED && r.taken(choices))
        .map(|r| r.row.entry.clone())
        .collect();
    if take.is_empty() {
        return Ok(None);
    }
    let text = match file.module.as_str() {
        "prompts" => {
            apply_prompt_entries(&file.ours, &file.ours_set, &file.theirs_set, &take, now_ms)?
        }
        REPOS => {
            let source = if file.ours_ok { &file.ours } else { &file.seed };
            apply_repo_entries(source, &file.theirs_set, &take)?
        }
        _ => apply_agent_entries(&file.ours, &file.theirs_set, &take)?,
    };
    match merged_problem(env, file, &text) {
        Some(problem) => Err(problem),
        None => Ok(Some(text)),
    }
}

pub(crate) fn result_for(
    env: &Env<'_>,
    file: &FilePlan,
    choices: &Choices,
    now_ms: i64,
) -> FileResult {
    let differs = |data: &[u8]| !(file.ours_ok && data == file.ours);
    if file.entry {
        return match merged(env, file, choices, now_ms) {
            Ok(None) => FileResult::default(),
            Ok(Some(data)) => FileResult {
                changed: differs(&data),
                data,
                ..FileResult::default()
            },
            Err(error) => FileResult {
                blocked: Some(invalid(&error)),
                ..FileResult::default()
            },
        };
    }
    match file.rows.first() {
        Some(row) if row.row.kind != BLOCKED && row.taken(choices) => match &file.theirs {
            Some(data) if row.theirs_ok => FileResult {
                changed: differs(data),
                data: data.clone(),
                ..FileResult::default()
            },
            _ => FileResult {
                remove: file.ours_ok,
                changed: file.ours_ok,
                ..FileResult::default()
            },
        },
        _ => FileResult::default(),
    }
}

/// Each changed file's text now and after a pull with every conflict kept local.
pub fn diffs(env: &Env<'_>, plan: &Plan, now_ms: i64) -> Vec<FileDiff> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    plan.files
        .iter()
        .filter_map(|file| {
            let result = result_for(env, file, &Choices::new(), now_ms);
            result.changed.then(|| FileDiff {
                module: file.module.clone(),
                file: file.file.clone(),
                current: text(&file.ours),
                current_exists: file.ours_ok,
                after: if result.remove {
                    String::new()
                } else {
                    text(&result.data)
                },
                after_exists: !result.remove,
            })
        })
        .collect()
}

pub fn preview(env: &Env<'_>, plan: &Plan, token: String, now_ms: i64) -> Preview {
    Preview {
        token,
        commit: plan.commit.clone(),
        rows: plan.rows(),
        files: diffs(env, plan, now_ms),
    }
}
