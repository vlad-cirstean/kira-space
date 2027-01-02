//! A temporary home with the real providers, and stand-ins for the secret store and the login
//! shell. No test sees the real home or a real CLI.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::clock::{Clock, SystemClock};
use kira_base::sync::lock;
use kira_config::{Projection, ProjectionError};
use kira_process::run::Env;
use kira_process::user_env::ProbeError;
use kira_svc_agentcfg::context::{self, ContextStore};
use kira_svc_agentcfg::secrets::{Opened, SecretStore, SecretStoreError};
use kira_svc_agentcfg::store::{self, ShellEnv, Store};
use kira_svc_agents::claude::Claude;
use kira_svc_agents::lookup::{Environ, LoginShell, Lookup};
use kira_svc_agents::opencode::{Inert, Opencode, Seams};
use kira_svc_agents::registry::Registry;
use kira_svc_agents::user_servers::{LIST_TTL, PRESENCE_TTL, UserServers};
use kira_wire::Secret;
use kira_wire::secrets::Status;
use serde::Serialize;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::{Options, Port};

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl Projection for Memory {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        Ok(lock(&self.0).clone())
    }

    fn record(&self, file: &str, value: &str, _: i64) -> Result<(), ProjectionError> {
        lock(&self.0).insert(file.to_owned(), value.to_owned());
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        lock(&self.0).remove(file);
        Ok(())
    }
}

/// Saved credentials, with the failures a test asks for.
#[derive(Default)]
pub(super) struct Secrets {
    pub values: Mutex<BTreeMap<String, String>>,
    pub unreadable: Mutex<BTreeSet<String>>,
    /// A `put` of this name fails.
    pub refused: Mutex<Option<String>>,
}

impl SecretStore for Secrets {
    fn status(&self) -> Status {
        Status::default()
    }

    fn names(&self) -> Result<Vec<String>, SecretStoreError> {
        let mut names: BTreeSet<String> = lock(&self.values).keys().cloned().collect();
        names.extend(lock(&self.unreadable).iter().cloned());
        Ok(names.into_iter().collect())
    }

    fn open(&self) -> Result<Opened, SecretStoreError> {
        let values = lock(&self.values)
            .iter()
            .map(|(name, value)| (name.clone(), Secret(value.clone())))
            .collect();
        let unreadable = lock(&self.unreadable)
            .iter()
            .map(|name| (name.clone(), "unreadable".to_owned()))
            .collect();
        Ok(Opened { values, unreadable })
    }

    fn put(&self, name: &str, value: &Secret) -> Result<(), SecretStoreError> {
        if lock(&self.refused).as_deref() == Some(name) {
            return Err(SecretStoreError(format!("cannot save {name}")));
        }
        lock(&self.values).insert(name.to_owned(), value.0.clone());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), SecretStoreError> {
        lock(&self.values).remove(name);
        Ok(())
    }
}

/// What the login shell exports.
pub(super) type Shell = Arc<Mutex<HashMap<String, OsString>>>;

struct FakeShell(Shell);

impl ShellEnv for FakeShell {
    fn probe<'a>(
        &'a self,
        _: &'a CancellationToken,
        names: &'a [&'a str],
    ) -> BoxFuture<'a, Result<HashMap<String, OsString>, ProbeError>> {
        let shell = lock(&self.0);
        let found = names
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), shell.get(*name)?.clone())))
            .collect();
        Box::pin(async { Ok(found) })
    }
}

/// `bin` is the only `PATH` of a provider's CLI; with no `SHELL` no login shell is asked.
fn providers(bin: &Path) -> Arc<Registry> {
    let env: Env = vec![("PATH".into(), bin.into())];
    let environ: Environ = Arc::new(move || env.clone());
    let lookup = Arc::new(Lookup::new(environ, Arc::new(LoginShell)));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let opencode = Opencode::new(Seams {
        lookup: Arc::clone(&lookup),
        system_paths: Vec::new(),
        clock: Arc::clone(&clock),
        links: Arc::new(Inert),
        profile: Arc::new(Inert),
        user_servers: Arc::new(UserServers::new(clock, LIST_TTL, PRESENCE_TTL)),
    });
    let claude = Claude::new(lookup, Vec::new());
    Arc::new(Registry::new(vec![Arc::new(claude), Arc::new(opencode)]))
}

pub(super) struct Rig {
    pub port: Port,
    pub settings: Arc<Store>,
    pub context: Arc<ContextStore>,
    pub secrets: Arc<Secrets>,
    pub shell: Shell,
    pub home: PathBuf,
    /// Where a test puts a `claude` of its own.
    pub bin: PathBuf,
    _dir: TempDir,
}

impl Rig {
    /// `environ` is the app's own environment; `shell` starts empty.
    pub(super) fn new(environ: Env) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path();
        let (home, bin) = (root.join("home"), root.join("bin"));
        fs::create_dir_all(&home).expect("home");
        fs::create_dir_all(&bin).expect("bin");
        let providers = providers(&bin);
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let secrets = Arc::new(Secrets::default());
        let shell = Shell::default();
        let saved: Arc<dyn SecretStore> = secrets.clone();
        let settings = Store::new(store::Options {
            dir: root.join("agent"),
            projection: Box::new(Memory::default()),
            providers: Arc::clone(&providers),
            secrets: Some(Arc::clone(&saved)),
            shell: Box::new(FakeShell(Arc::clone(&shell))),
            environ: environ.clone(),
            app: "Space".to_owned(),
            hermetic: None,
            clock: Arc::clone(&clock),
        });
        let settings = Arc::new(settings.expect("settings store"));
        let context = ContextStore::new(context::Options {
            dir: root.join("agent"),
            snapshot_dir: root.join("snapshots"),
            projection: Box::new(Memory::default()),
            app: "Space".to_owned(),
            keeps_on_resume: Arc::new(Vec::new),
            clock: Arc::clone(&clock),
        });
        let context = Arc::new(context.expect("context store"));
        let port = Port::new(Options {
            settings: Arc::clone(&settings),
            context: Arc::clone(&context),
            secrets: Some(saved),
            providers,
            shell: Box::new(FakeShell(Arc::clone(&shell))),
            environ,
            home: home.clone(),
            clock,
        });
        Self {
            port,
            settings,
            context,
            secrets,
            shell,
            home,
            bin,
            _dir: dir,
        }
    }

    /// Writes a file under the home folder.
    pub(super) fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.home.join(name);
        let parent = path.parent().expect("a parent");
        fs::create_dir_all(parent).expect("folder");
        fs::write(&path, text).expect("write");
        path
    }
}

/// A value of a Go contract.
pub(super) fn recorded(file: &str, key: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../kira-space/tests/contract")
        .join(file);
    let text = fs::read_to_string(path).expect("contract");
    let mut all: Value = serde_json::from_str(&text).expect("json");
    all.get_mut(key).expect("recorded value").take()
}

/// A preview as its contract keeps it, the token masked.
pub(super) fn masked(preview: &impl Serialize) -> Value {
    let mut value = serde_json::to_value(preview).expect("json");
    value["token"] = json!("<masked>");
    value
}

pub(super) fn save_settings(rig: &Rig, text: &str) {
    let hash = rig.settings.view().expect("view").hash;
    rig.settings.save(text, &hash).expect("save settings");
}
