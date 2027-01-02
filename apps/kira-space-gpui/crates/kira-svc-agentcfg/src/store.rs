//! The settings folder.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_config::{
    ConfigError, Decode, DocModel, Folder, FolderOptions, FolderWatch, Problem, Projection,
};
use kira_files::watch::ServiceWatchError;
use kira_files::{Kind, Service};
use kira_messages::text::backend::CoreConfigTextTooLargeBody;
use kira_process::run::Env;
use kira_process::user_env::{ProbeError, probe_env};
use kira_svc_agents::provider::AgentSettings;
use kira_svc_agents::registry::Registry;
use regex::Regex;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

use crate::docs;
use crate::error::SettingsError;
use crate::model::Settings;
use crate::prepare::RunFiles;
use crate::schema;
use crate::secrets::SecretStore;

pub const FILE: &str = "settings.yaml";
/// The cap of the file, which every launch reads.
pub const MAX_BYTES: usize = 256 << 10;

/// The variables of the user's login shell.
pub trait ShellEnv: Send + Sync {
    fn probe<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        names: &'a [&'a str],
    ) -> BoxFuture<'a, Result<HashMap<String, OsString>, ProbeError>>;
}

pub struct LoginShellEnv;

impl ShellEnv for LoginShellEnv {
    fn probe<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        names: &'a [&'a str],
    ) -> BoxFuture<'a, Result<HashMap<String, OsString>, ProbeError>> {
        Box::pin(probe_env(cancel, names))
    }
}

pub type Hermetic = Arc<dyn Fn() -> bool + Send + Sync>;

pub struct Options {
    /// The shared agent folder.
    pub dir: PathBuf,
    /// The last good settings.
    pub projection: Box<dyn Projection>,
    pub providers: Arc<Registry>,
    /// `None`: no value can be read or saved.
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// Asked first for a `${NAME}` reference, then `environ`.
    pub shell: Box<dyn ShellEnv>,
    pub environ: Env,
    /// "Space" or "Studio", for the header of `AGENTS.md`.
    pub app: String,
    /// Read at each launch; `None` means off.
    pub hermetic: Option<Hermetic>,
    pub clock: Arc<dyn Clock>,
}

/// What the login shell answered, asked once per name.
#[derive(Default)]
pub(crate) struct Probed {
    pub(crate) values: HashMap<String, String>,
    pub(crate) asked: HashSet<String>,
    pub(crate) warned: bool,
}

/// A folder of the agent settings, whose one file is named by `name`.
pub(crate) fn folder<T: Serialize + DeserializeOwned>(
    dir: PathBuf,
    ext: &str,
    name: Regex,
    decode: impl Decode<T> + 'static,
    projection: Box<dyn Projection>,
    clock: Arc<dyn Clock>,
) -> Folder<T> {
    Folder::new(FolderOptions {
        dir,
        ext: ext.to_owned(),
        name: Some(name),
        decode: Box::new(decode),
        projection,
        now: Box::new(move || clock.now().timestamp().as_millisecond()),
    })
}

pub struct Store {
    pub(crate) folder: Folder<Settings>,
    /// The folder's decode, for a text not yet saved.
    decode: Arc<dyn Decode<Settings>>,
    pub(crate) doc_model: DocModel,
    pub(crate) providers: Arc<Registry>,
    /// The provider ids with a settings section, in registration order.
    pub(crate) sections: Vec<String>,
    pub(crate) secrets: Option<Arc<dyn SecretStore>>,
    pub(crate) shell: Box<dyn ShellEnv>,
    pub(crate) environ: Env,
    pub(crate) hermetic: Option<Hermetic>,
    save: Mutex<()>,
    pub(crate) runs: Mutex<Vec<Weak<RunFiles>>>,
    pub(crate) probed: tokio::sync::Mutex<Probed>,
    /// The providers already warned about for taking no settings.
    pub(crate) unsupported: Mutex<BTreeSet<&'static str>>,
}

impl Store {
    /// Creates nothing on disk.
    pub fn new(options: Options) -> Result<Self, SettingsError> {
        let (schema, sections) = schema::assemble(&options.providers)?;
        let doc_model = docs::section(&schema, &options.app);
        let name = Regex::new(r"^settings\.yaml$").map_err(SettingsError::failed)?;
        let decode = move |file: &str, text: &[u8]| {
            if text.len() > MAX_BYTES {
                return Err(Problem {
                    message: CoreConfigTextTooLargeBody { limit: &MAX_BYTES }.to_string(),
                    ..Problem::default()
                });
            }
            Decode::decode(&schema, file, text)
        };
        let decode: Arc<dyn Decode<Settings>> = Arc::new(decode);
        let saved = Arc::clone(&decode);
        let folder = folder(
            options.dir,
            ".yaml",
            name,
            move |file: &str, text: &[u8]| saved.decode(file, text),
            options.projection,
            options.clock,
        );
        Ok(Self {
            folder,
            decode,
            doc_model,
            providers: options.providers,
            sections,
            secrets: options.secrets,
            shell: options.shell,
            environ: options.environ,
            hermetic: options.hermetic,
            save: Mutex::default(),
            runs: Mutex::default(),
            probed: tokio::sync::Mutex::default(),
            unsupported: Mutex::default(),
        })
    }

    /// The file's settings, or the last good ones while it is invalid.
    pub fn settings(&self) -> Option<Settings> {
        self.folder.get(FILE)?.value
    }

    /// What is wrong with `text` as the file, without saving it.
    pub fn check(&self, text: &str) -> Result<(), Problem> {
        self.decode.decode(FILE, text.as_bytes()).map(|_| ())
    }

    /// The settings as one provider's input, references as typed; `None` without settings.
    pub fn for_provider(&self, id: &str) -> Result<Option<AgentSettings>, SettingsError> {
        self.settings()
            .map(|settings| settings.as_typed(id))
            .transpose()
    }

    /// Writes `text` as the file. A file changed since `base_hash` (empty for none) is refused.
    pub fn save(&self, text: &str, base_hash: &str) -> Result<(), SettingsError> {
        let _guard = kira_base::sync::lock(&self.save);
        let path = self.folder.dir().join(FILE);
        let current = match Service::host().read(&path, 0) {
            Ok((current, _)) => current,
            Err(error) if error.kind() == Kind::NotFound => Vec::new(),
            Err(error) => {
                return Err(SettingsError::Failed(format!(
                    "agentcfg: read {FILE}: {error}"
                )));
            }
        };
        if kira_config::text_hash(&current) != base_hash {
            return Err(SettingsError::Conflict);
        }
        match self.folder.save(FILE, "", text.as_bytes()) {
            Ok(_) => Ok(()),
            Err(ConfigError::Conflict) => Err(SettingsError::Conflict),
            Err(error @ ConfigError::Invalid(_)) => Err(SettingsError::Invalid(error.to_string())),
            Err(error) => Err(SettingsError::failed(error)),
        }
    }

    /// Calls `on_change`, debounced, when the folder changes; drive the future to watch.
    pub fn watch(
        &self,
        on_change: impl FnMut() + Send + 'static,
    ) -> Result<(FolderWatch, impl Future<Output = ()> + Send + 'static), ServiceWatchError> {
        self.folder.watch(on_change)
    }
}
