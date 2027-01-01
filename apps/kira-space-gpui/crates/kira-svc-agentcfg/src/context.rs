//! The shared agent context: `context.md` and the snapshot a launch reads.

use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_config::{
    ConfigError, DocModel, Folder, FolderOptions, FolderWatch, Problem, Projection, text_hash,
};
use kira_files::watch::ServiceWatchError;
use kira_files::{FileKind, Kind, Perm, Service, WriteOptions};
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_CONTEXT_CHANGED_BODY, CORE_CONFIG_TEXT_ENCODING_BODY,
};
use kira_messages::text::backend::CoreConfigTextTooLargeBody;
use kira_wire::agentctx::{View, ViewProblem};
use regex::Regex;

use crate::error::SettingsError;

pub const FILE: &str = "context.md";
/// The cap of the context, which is added to every launch.
pub const MAX_BYTES: usize = 32 << 10;
const FOLDER: &str = "agent";
const INTRO: &str = include_str!("context_intro.md");
const SNAPSHOT: &str = "AGENTS.md";
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The providers whose resumed conversation keeps its recorded context.
pub type KeepsOnResume = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextError {
    /// The file changed since it was loaded.
    Conflict,
    /// The text cannot be saved.
    Invalid(String),
    Failed(String),
}

impl ContextError {
    fn failed(what: &str, why: impl fmt::Display) -> Self {
        Self::Failed(format!("agent context: {what}: {why}"))
    }
}

impl fmt::Display for ContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict => f.write_str(CORE_AGENT_CONTEXT_CHANGED_BODY.text()),
            Self::Invalid(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ContextError {}

pub struct Options {
    /// The shared agent folder.
    pub dir: PathBuf,
    /// Where the copies that launches read are kept.
    pub snapshot_dir: PathBuf,
    /// The last good text.
    pub projection: Box<dyn Projection>,
    /// "Space" or "Studio", for the header of `AGENTS.md`.
    pub app: String,
    pub keeps_on_resume: KeepsOnResume,
    pub clock: Arc<dyn Clock>,
}

pub struct ContextStore {
    folder: Folder<String>,
    snapshot_dir: PathBuf,
    app: String,
    keeps_on_resume: KeepsOnResume,
    clock: Arc<dyn Clock>,
    save: Mutex<()>,
    /// Serializes snapshot writes; true once old copies were pruned.
    pruned: Mutex<bool>,
}

fn decode(_: &str, text: &[u8]) -> Result<String, Problem> {
    if text.len() > MAX_BYTES {
        return Err(Problem {
            message: CoreConfigTextTooLargeBody { limit: &MAX_BYTES }.to_string(),
            ..Problem::default()
        });
    }
    std::str::from_utf8(text)
        .map(str::to_owned)
        .map_err(|error| {
            let valid = &text[..error.valid_up_to()];
            let breaks = valid.iter().filter(|&&byte| byte == b'\n').count();
            Problem {
                line: i64::try_from(breaks).map_or(i64::MAX, |breaks| breaks + 1),
                message: CORE_CONFIG_TEXT_ENCODING_BODY.text().to_owned(),
                ..Problem::default()
            }
        })
}

impl ContextStore {
    /// Creates nothing on disk.
    pub fn new(options: Options) -> Result<Self, SettingsError> {
        let name = Regex::new(r"^context\.md$").map_err(SettingsError::failed)?;
        let clock = Arc::clone(&options.clock);
        let folder = Folder::new(FolderOptions {
            dir: options.dir,
            ext: ".md".to_owned(),
            name: Some(name),
            decode: Box::new(decode),
            projection: options.projection,
            now: Box::new(move || clock.now().timestamp().as_millisecond()),
        });
        Ok(Self {
            folder,
            snapshot_dir: options.snapshot_dir,
            app: options.app,
            keeps_on_resume: options.keeps_on_resume,
            clock: options.clock,
            save: Mutex::default(),
            pruned: Mutex::default(),
        })
    }

    /// The file's text, hash and state. A valid file is recorded as the last good one.
    pub fn view(&self) -> View {
        let mut view = View {
            folder: FOLDER.to_owned(),
            file: FILE.to_owned(),
            path: self.folder.dir().join(FILE).to_string_lossy().into_owned(),
            editable: true,
            max_bytes: i64::try_from(MAX_BYTES).unwrap_or(i64::MAX),
            keeps_on_resume: (self.keeps_on_resume)(),
            ..View::default()
        };
        let Some(entry) = self.folder.get(FILE) else {
            return view;
        };
        view.exists = true;
        view.hash = entry.hash;
        if let Some(problem) = entry.problem {
            view.problem = Some(ViewProblem {
                line: problem.line,
                message: problem.message,
            });
            view.last_good = entry.value.is_some();
        }
        let read = self.folder.read(FILE).ok();
        match read.and_then(|(text, hash)| Some((String::from_utf8(text).ok()?, hash))) {
            Some((text, hash)) => {
                view.text = text;
                view.hash = hash;
            }
            None => view.editable = false,
        }
        view
    }

    /// Writes `text` as the file. A file changed since `base_hash` (empty for none) is refused.
    pub fn save(&self, text: &str, base_hash: &str) -> Result<View, ContextError> {
        let _guard = lock(&self.save);
        let current = match self.folder.read(FILE) {
            Ok((_, hash)) => hash,
            Err(ConfigError::File(error)) if error.kind() == Kind::NotFound => String::new(),
            Err(error) => return Err(ContextError::failed("read", error)),
        };
        if current != base_hash {
            return Err(ContextError::Conflict);
        }
        match self.folder.save(FILE, "", text.as_bytes()) {
            Ok(_) => Ok(self.view()),
            Err(error @ ConfigError::Invalid(_)) => Err(ContextError::Invalid(error.to_string())),
            Err(error) => Err(ContextError::failed("save", error)),
        }
    }

    /// The copy a launch reads, of the last good text; `None` when there is no context. An error
    /// must fail the launch, which would else start without its context.
    pub fn snapshot(&self) -> Result<Option<PathBuf>, ContextError> {
        let Some(text) = self.folder.get(FILE).and_then(|entry| entry.value) else {
            return Ok(None);
        };
        if text.trim().is_empty() {
            return Ok(None);
        }
        let mut name = text_hash(text.as_bytes());
        name.truncate(16);
        let path = self.snapshot_dir.join(&name).join(SNAPSHOT);
        let mut pruned = lock(&self.pruned);
        let since = self.clock.now().timestamp().as_millisecond();
        let now = UNIX_EPOCH + Duration::from_millis(u64::try_from(since).unwrap_or_default());
        let files = Service::host_private();
        let fresh = files.stat(&path).is_err();
        if fresh {
            let options = WriteOptions {
                mode: Some(0o600),
                perm: Perm::Static,
                ..WriteOptions::default()
            };
            files
                .write(&path, text.as_bytes(), &options)
                .map_err(|error| ContextError::failed("write snapshot", error))?;
        } else {
            files
                .set_times(&path, now)
                .map_err(|error| ContextError::failed("touch snapshot", error))?;
        }
        if fresh || !*pruned {
            *pruned = true;
            prune(&self.snapshot_dir, &name, now);
        }
        Ok(Some(path))
    }

    /// Calls `on_change`, debounced, when the folder's Markdown files change; drive the future to
    /// watch.
    pub fn watch(
        &self,
        on_change: impl FnMut() + Send + 'static,
    ) -> Result<(FolderWatch, impl Future<Output = ()> + Send + 'static), ServiceWatchError> {
        self.folder.watch(on_change)
    }

    /// The context file's section of the folder's `AGENTS.md`.
    pub fn doc_model(&self) -> DocModel {
        DocModel {
            app: self.app.clone(),
            title: "Kira agent folder".to_owned(),
            intro: INTRO.to_owned(),
            pattern: FILE.to_owned(),
            format: "Markdown".to_owned(),
            singleton: true,
            max_bytes: MAX_BYTES,
            ..DocModel::default()
        }
    }
}

/// Drops the copies no launch used for 30 days, except `keep`. Best effort.
fn prune(dir: &Path, keep: &str, now: SystemTime) {
    let files = Service::host_private();
    let Ok(found) = files.read_dir(dir) else {
        return;
    };
    for entry in found {
        if entry.info.kind != FileKind::Dir || entry.name == keep {
            continue;
        }
        let folder = dir.join(&entry.name);
        let used = files
            .stat(&folder.join(SNAPSHOT))
            .map_or(entry.info.modified, |info| info.modified);
        if now.duration_since(used).is_ok_and(|age| age > KEEP)
            && files.remove_all(&folder).is_err()
        {
            tracing::debug!(scope = "ade", "agent context: old snapshot kept");
        }
    }
}

#[cfg(test)]
mod tests;
