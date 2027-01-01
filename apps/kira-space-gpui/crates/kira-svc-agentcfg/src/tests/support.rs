//! A provider, a secret store and a login shell that stand in for the real ones.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::clock::SystemClock;
use kira_config::{Projection, ProjectionError};
use kira_process::user_env::ProbeError;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::interactive::{Interactive, InteractiveSpec, Launch as Command};
use kira_svc_agents::mcp::{
    Installer, ListCommand, McpHost, McpServer, McpTool, ToolArgs, ToolPolicy,
};
use kira_svc_agents::provider::{
    AgentSettings, Catalog, LaunchKind, Locator, NativeConfig, NativeFile, Provider, SettingsHost,
};
use kira_svc_agents::registry::Registry;
use kira_svc_agents::sandbox::{ApiHosts, SandboxDenyInput, SandboxNeeds, Sandboxed, Spellings};
use kira_wire::Secret;
use kira_wire::secrets::Status;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::prepare::Launch;
use crate::secrets::{Opened, SecretStore, SecretStoreError};
use crate::store::{Options, ShellEnv, Store};

pub(super) struct Fake;

impl Locator for Fake {
    fn locate<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: &'a str,
    ) -> BoxFuture<'a, Result<PathBuf, AgentError>> {
        Box::pin(async { Ok(PathBuf::from("/bin/fake")) })
    }

    fn available(&self) -> Result<(), AgentError> {
        Ok(())
    }
}

impl Interactive for Fake {
    fn interactive_command(&self, _: &InteractiveSpec) -> Command {
        Command::default()
    }

    fn with_prompt(&self, command: &str, _: &str) -> String {
        command.to_owned()
    }
}

impl Sandboxed for Fake {
    fn sandbox_needs(&self, _: &Path, _: Option<&Path>) -> SandboxNeeds {
        SandboxNeeds::default()
    }

    fn sandbox_denies(&self, _: &SandboxDenyInput, _: Spellings<'_>) -> Vec<String> {
        Vec::new()
    }

    fn api_hosts(&self, _: &dyn Fn(&str) -> Option<String>) -> ApiHosts {
        ApiHosts::default()
    }
}

impl McpHost for Fake {
    fn mcp_config(&self, servers: &[McpServer]) -> Result<Vec<u8>, AgentError> {
        let all: BTreeMap<&str, _> = servers
            .iter()
            .map(|s| {
                let entry = json!({"url": s.url, "headers": s.headers, "command": s.command,
                    "args": s.args, "env": s.env});
                (s.name.as_str(), entry)
            })
            .collect();
        Ok(serde_json::to_vec(&all).unwrap_or_default())
    }

    fn mcp_tool_name(&self, tool: &McpTool) -> String {
        tool.tool.clone()
    }

    fn tool_args(&self, _: &ToolPolicy) -> ToolArgs {
        ToolArgs::default()
    }

    fn list_command(&self) -> &dyn ListCommand {
        unimplemented!("no test lists servers")
    }

    fn installer(&self) -> &dyn Installer {
        unimplemented!("no test installs")
    }
}

impl Provider for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }
    fn label(&self) -> &'static str {
        "Fake"
    }
    fn command(&self) -> &'static str {
        "fake"
    }
    fn product_label(&self) -> &'static str {
        "Fake Agent"
    }
    fn headless_label(&self) -> &'static str {
        "fake -p"
    }
    fn model_label(&self, alias: &str) -> String {
        alias.to_owned()
    }
    fn models(&self) -> Catalog {
        Catalog::default()
    }
    fn settings_host(&self) -> Option<&dyn SettingsHost> {
        Some(self)
    }
}

impl SettingsHost for Fake {
    fn settings_schema(&self) -> &'static str {
        r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object",
            "additionalProperties":false,"properties":{
              "model":{"type":"string"},
              "options":{"type":"object","additionalProperties":{"type":"number"}},
              "skip_hooks":{"type":"array","items":{"type":"string"}}}}"#
    }

    fn render_settings(
        &self,
        settings: &AgentSettings,
        _: LaunchKind,
    ) -> Result<NativeConfig, AgentError> {
        let file = |role: &str, data: Vec<u8>| NativeFile {
            role: role.to_owned(),
            name: format!("{role}.json"),
            data,
            inline: false,
        };
        let mut out = NativeConfig::default();
        if !settings.mcp.is_empty() {
            out.files.push(file("mcp", self.mcp_config(&settings.mcp)?));
        }
        if !settings.section.is_empty() {
            out.files
                .push(file("settings", settings.section.clone().into_bytes()));
        }
        out.env = settings
            .env
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Ok(out)
    }

    fn kira_adds(&self) -> Vec<String> {
        vec!["added".to_owned()]
    }
}

#[derive(Default)]
pub(super) struct Memory(Mutex<HashMap<String, String>>);

impl Projection for Memory {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        Ok(kira_base::sync::lock(&self.0).clone())
    }

    fn record(&self, file: &str, value: &str, _: i64) -> Result<(), ProjectionError> {
        kira_base::sync::lock(&self.0).insert(file.to_owned(), value.to_owned());
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        kira_base::sync::lock(&self.0).remove(file);
        Ok(())
    }
}

pub(super) struct Secrets(pub(super) BTreeMap<String, Secret>);

impl SecretStore for Secrets {
    fn status(&self) -> Status {
        Status::default()
    }

    fn names(&self) -> Result<Vec<String>, SecretStoreError> {
        Ok(self.0.keys().cloned().collect())
    }

    fn open(&self) -> Result<Opened, SecretStoreError> {
        Ok(Opened {
            values: self.0.clone(),
            unreadable: BTreeMap::new(),
        })
    }

    fn put(&self, _: &str, _: &Secret) -> Result<(), SecretStoreError> {
        Ok(())
    }

    fn delete(&self, _: &str) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

/// A login shell that does not start.
pub(super) struct NoShell;

impl ShellEnv for NoShell {
    fn probe<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: &'a [&'a str],
    ) -> BoxFuture<'a, Result<HashMap<String, OsString>, ProbeError>> {
        Box::pin(async { Err(ProbeError::NoLoginShell) })
    }
}

pub(super) struct Rig {
    pub(super) temp: tempfile::TempDir,
    pub(super) store: Store,
}

impl Rig {
    pub(super) fn new(text: &str) -> Self {
        let temp = tempfile::tempdir().expect("temp dir");
        let secrets = Secrets(BTreeMap::from([(
            "token".to_owned(),
            Secret("s3cret-value".to_owned()),
        )]));
        let store = Store::new(Options {
            dir: temp.path().join("agent"),
            projection: Box::new(Memory::default()),
            providers: Arc::new(Registry::new(vec![Arc::new(Fake)])),
            secrets: Some(Arc::new(secrets)),
            shell: Box::new(NoShell),
            environ: vec![("HOME_DIR".into(), "/h".into())],
            app: "Space".to_owned(),
            hermetic: None,
            clock: Arc::new(SystemClock),
        })
        .expect("store");
        store.save(text, "").expect("save");
        Self { temp, store }
    }

    pub(super) fn launch(&self) -> Launch {
        Launch {
            provider: Arc::new(Fake),
            kind: LaunchKind::Headless,
            dir: self.temp.path().join("run"),
            stem: "a".to_owned(),
        }
    }

    /// The names left in the run folder.
    pub(super) fn left(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.temp.path().join("run")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        names
    }
}
