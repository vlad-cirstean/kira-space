//! Preview and apply of an export: the app's settings and context as the provider's own files.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kira_config::{RefKind, refs};
use kira_messages::messages::catalog::backend::CORE_AGENT_PORT_EXPORT_PLAINTEXT_BODY;
use kira_messages::text::backend::{
    CoreAgentPortExportCollisionBody, CoreAgentPortExportNoContextBody,
    CoreAgentPortExportNoFormBody, CoreAgentPortExportOpencodeEnvUnsetBody,
};
use kira_svc_agents::mcp::{JsonInstaller, McpServer, OUTCOME_INSTALL_FAILED, OUTCOME_INSTALLED};
use kira_svc_agents::provider::AgentSettings;
use kira_wire::agentport::{
    ExportApplyArgs, ExportFile, ExportPreview, ExportPreviewArgs, ExportServer, PortResult,
    ServerResult, Skipped,
};
use tokio_util::sync::CancellationToken;

use crate::classify::{Place, classify, has_secret};
use crate::error::PortError;
use crate::files::{CONTEXT_MODE, resolve_target, write_file};
use crate::mask::mask;
use crate::names::secret_env_name;
use crate::port::{Port, Preview};
use crate::read::{MAX_CONTEXT, MAX_MAIN, read_if_exists};
use crate::targets::{CLAUDE, ROLE_CONTEXT, Targets};

/// What an export preview keeps for its apply. It holds file bytes, so it is never printed.
#[derive(Default)]
pub struct ExportPlan {
    pub(crate) provider: String,
    pub(crate) files: Vec<Planned>,
    pub(crate) servers: Vec<PlannedServer>,
    /// For the CLI that registers the servers.
    pub(crate) cli_env: Vec<(String, String)>,
    /// Claude's main file, backed up before its CLI rewrites it.
    pub(crate) claude_main: Option<PathBuf>,
}

/// One file an export may write.
pub(crate) struct Planned {
    pub(crate) role: &'static str,
    /// Links followed.
    pub(crate) path: PathBuf,
    pub(crate) exists: bool,
    pub(crate) before: Vec<u8>,
    pub(crate) after: Vec<u8>,
    pub(crate) mode: u32,
    pub(crate) new_mode: u32,
    /// What of the file's bytes the staleness check compares.
    pub(crate) compared: fn(&[u8]) -> Vec<u8>,
}

impl Planned {
    fn changed(&self) -> bool {
        self.before != self.after
    }

    /// The text of the diff: JSON is masked, the context is the user's own prose.
    fn shown(&self, data: &[u8]) -> String {
        let text = String::from_utf8_lossy(data);
        if self.role == ROLE_CONTEXT {
            text.into_owned()
        } else {
            mask(&text)
        }
    }
}

pub(crate) struct PlannedServer {
    pub(crate) row: ExportServer,
    /// The CLI's document; references, never values.
    pub(crate) document: String,
}

/// Settings text with references in a CLI's form; `None` where it has none.
pub(crate) type RefOut = fn(&str, &dyn Fn(&str) -> String) -> Option<String>;

/// How one CLI writes a reference.
#[derive(Clone, Copy)]
pub(crate) struct Dialect {
    pub(crate) refs: RefOut,
    pub(crate) agent: &'static str,
}

/// The variable each secret travels as, and the first two that would share one.
#[derive(Default)]
struct Variables {
    secrets: BTreeMap<String, String>,
    collision: Option<(String, String, String)>,
}

impl Variables {
    fn name(&mut self, secret: &str) -> String {
        let variable = secret_env_name(secret);
        if let Some(other) = self.secrets.get(&variable)
            && other != secret
        {
            self.collision = Some((other.clone(), secret.to_owned(), variable.clone()));
        }
        self.secrets.insert(variable.clone(), secret.to_owned());
        variable
    }
}

/// Collects what an export leaves out and what the user must set.
#[derive(Default)]
pub(crate) struct Exporter {
    skipped: Vec<Skipped>,
    pub(crate) notes: Vec<String>,
    env_names: BTreeSet<String>,
    variables: RefCell<Variables>,
}

impl Exporter {
    pub(crate) fn skip(&mut self, what: &str, reason: impl Into<String>) {
        self.skipped.push(Skipped {
            what: what.to_owned(),
            reason: reason.into(),
        });
    }

    /// One field that takes references, in `dialect`. A plain credential or a text without that
    /// form blocks its item.
    fn field(
        &mut self,
        what: &str,
        place: Place<'_>,
        value: &str,
        dialect: Dialect,
    ) -> Option<String> {
        if has_secret(&classify(place, value)) {
            self.skip(what, CORE_AGENT_PORT_EXPORT_PLAINTEXT_BODY.text());
            return None;
        }
        let variables = &self.variables;
        let Some(out) = (dialect.refs)(value, &|name| variables.borrow_mut().name(name)) else {
            let reason = CoreAgentPortExportNoFormBody {
                agent: &dialect.agent,
            };
            self.skip(what, reason.to_string());
            return None;
        };
        for found in refs(value).unwrap_or_default() {
            self.env_names.insert(match found.kind {
                RefKind::Secret => secret_env_name(&found.name),
                RefKind::Env => found.name,
            });
        }
        Some(out)
    }

    /// `server` with every field in `dialect`; `None` when one blocks it. Each blocked field is
    /// listed.
    pub(crate) fn server(&mut self, server: &McpServer, dialect: Dialect) -> Option<McpServer> {
        let what = format!("mcp_servers.{}", server.name);
        let mut whole = true;
        let mut field = |name: &str, place: Place<'_>, value: &str| {
            let out = self.field(&format!("{what}.{name}"), place, value, dialect);
            whole &= out.is_some();
            out.unwrap_or_default()
        };
        let mut out = McpServer {
            name: server.name.clone(),
            ..McpServer::default()
        };
        if server.url.is_empty() {
            out.command = field("command", Place::Command, &server.command);
            for (name, value) in &server.env {
                let value = field(&format!("env.{name}"), Place::Env(name), value);
                out.env.insert(name.clone(), value);
            }
            let mut previous = "";
            for (at, value) in server.args.iter().enumerate() {
                let place = Place::Arg(previous);
                out.args.push(field(&format!("args.{at}"), place, value));
                previous = value;
            }
        } else {
            out.url = field("url", Place::Url, &server.url);
            for (name, value) in &server.headers {
                let value = field(&format!("headers.{name}"), Place::Header(name), value);
                out.headers.insert(name.clone(), value);
            }
        }
        whole.then_some(out)
    }
}

fn unchanged(data: &[u8]) -> Vec<u8> {
    data.to_vec()
}

impl Port {
    /// `path` as it is now, its planned text still the same.
    pub(crate) fn planned(
        &self,
        role: &'static str,
        path: &Path,
        new_mode: u32,
        max: u64,
    ) -> Result<Planned, PortError> {
        let path = resolve_target(path)?;
        let found = read_if_exists(&path, max)
            .map_err(|error| PortError::BadRequest(error.problem(&path, max)))?;
        let exists = found.is_some();
        let (before, mode) = found.map_or((Vec::new(), 0), |found| (found.data, found.mode));
        Ok(Planned {
            role,
            path,
            exists,
            after: before.clone(),
            before,
            mode,
            new_mode,
            compared: unchanged,
        })
    }

    /// The provider's settings with references as typed.
    pub(crate) fn typed_settings(&self, provider: &str) -> Result<AgentSettings, PortError> {
        Ok(self
            .options
            .settings
            .for_provider(provider)?
            .unwrap_or_default())
    }

    /// The context file, replaced whole by `context.md`; an empty one leaves the user's alone.
    fn export_context(
        &self,
        exporter: &mut Exporter,
        targets: &Targets,
        text: &str,
    ) -> Result<Option<Planned>, PortError> {
        let Some(path) = targets.path(ROLE_CONTEXT) else {
            return Ok(None);
        };
        let mut file = self.planned(ROLE_CONTEXT, path, CONTEXT_MODE, MAX_CONTEXT)?;
        if text.trim().is_empty() {
            let name = path.file_name().unwrap_or(path.as_os_str());
            let name = name.to_string_lossy();
            let note = CoreAgentPortExportNoContextBody { file: &name };
            exporter.notes.push(note.to_string());
        } else {
            file.after = text.as_bytes().to_vec();
        }
        Ok(Some(file))
    }

    /// Renders the settings and context as the provider's files and shows the diff, writing
    /// nothing.
    pub async fn export_preview(
        &self,
        cancel: &CancellationToken,
        args: &ExportPreviewArgs,
    ) -> Result<ExportPreview, PortError> {
        let (targets, provider) = self.known(cancel, &args.provider).await?;
        let (settings, context) = self.editable_views()?;
        let mut exporter = Exporter::default();
        let mut plan = ExportPlan {
            provider: args.provider.clone(),
            ..ExportPlan::default()
        };
        let mut cli_missing = false;
        if args.provider == CLAUDE {
            let folder = Path::new(&settings.path).parent().unwrap_or(Path::new("."));
            cli_missing = self
                .export_claude(
                    cancel,
                    provider.as_ref(),
                    &targets,
                    folder,
                    &mut exporter,
                    &mut plan,
                )
                .await?;
        } else {
            self.export_opencode(&targets, &mut exporter, &mut plan)?;
        }
        if let Some((a, b, name)) = &exporter.variables.borrow().collision {
            let why = CoreAgentPortExportCollisionBody { a, b, name };
            return Err(PortError::BadRequest(why.to_string()));
        }
        plan.files
            .extend(self.export_context(&mut exporter, &targets, &context.text)?);
        let env_names: Vec<String> = std::mem::take(&mut exporter.env_names)
            .into_iter()
            .collect();
        if args.provider != CLAUDE && !env_names.is_empty() {
            let names: Vec<&str> = env_names.iter().map(String::as_str).collect();
            let set = self.env(cancel, &names).await;
            let unset: Vec<&str> = names
                .into_iter()
                .filter(|name| !set.contains_key(*name))
                .collect();
            if !unset.is_empty() {
                let names = unset.join(", ");
                let note = CoreAgentPortExportOpencodeEnvUnsetBody { names: &names };
                exporter.notes.push(note.to_string());
            }
        }
        let files = plan.files.iter().map(|file| ExportFile {
            role: file.role.to_owned(),
            path: self.display(&file.path),
            exists: file.exists,
            changed: file.changed(),
            before: file.shown(&file.before),
            after: file.shown(&file.after),
            language: if file.role == ROLE_CONTEXT {
                "markdown".to_owned()
            } else {
                "json".to_owned()
            },
        });
        let mut preview = ExportPreview {
            token: String::new(),
            provider: args.provider.clone(),
            files: files.collect(),
            servers: plan.servers.iter().map(|s| s.row.clone()).collect(),
            env_names,
            skipped: exporter.skipped,
            notes: exporter.notes,
            cli_missing,
        };
        preview.token = self.keep(Preview::Export(Box::new(plan)))?;
        Ok(preview)
    }

    /// Writes the confirmed files, each after a backup, then registers the MCP servers. A file
    /// changed since the preview is a conflict and nothing is written.
    pub async fn export_apply(
        &self,
        cancel: &CancellationToken,
        args: &ExportApplyArgs,
    ) -> Result<PortResult, PortError> {
        let plan = self.take_export(&args.token)?;
        let chosen: Vec<&Planned> = plan
            .files
            .iter()
            .filter(|file| args.files.iter().any(|role| role == file.role) && file.changed())
            .collect();
        for file in &chosen {
            let current = read_if_exists(&file.path, MAX_MAIN).map_err(|_| PortError::stale())?;
            let current = current.map_or_else(Vec::new, |found| found.data);
            if (file.compared)(&current) != (file.compared)(&file.before) {
                return Err(PortError::stale());
            }
        }
        let mut result = PortResult::default();
        for file in chosen {
            if file.exists {
                let backup = self.backup(&file.path, &file.before, file.mode)?;
                result.backups.push(backup.display().to_string());
            }
            write_file(&file.path, &file.after, file.new_mode)?;
            result.written.push(file.path.display().to_string());
        }
        if args.servers && !plan.servers.is_empty() {
            self.register(cancel, &plan, &mut result).await;
        }
        Ok(result)
    }

    /// Registers each server through the CLI, stopping at the first failure.
    async fn register(
        &self,
        cancel: &CancellationToken,
        plan: &ExportPlan,
        result: &mut PortResult,
    ) {
        let provider = self.options.providers.get(&plan.provider);
        let installer: Option<&dyn JsonInstaller> = provider
            .as_deref()
            .and_then(|provider| provider.installer().json());
        let Some(installer) = installer else {
            return;
        };
        if let Err(error) = self.backup_main(plan, result) {
            result.servers.push(ServerResult {
                name: String::new(),
                outcome: OUTCOME_INSTALL_FAILED.to_owned(),
                detail: error.to_string(),
            });
            return;
        }
        for server in &plan.servers {
            let name = &server.row.name;
            let done = installer
                .install_json(cancel, name, &server.document, &plan.cli_env)
                .await;
            let installed = done.outcome == OUTCOME_INSTALLED;
            result.servers.push(ServerResult {
                name: name.clone(),
                outcome: done.outcome,
                detail: done.detail,
            });
            if !installed {
                return;
            }
        }
    }

    /// Claude's main file, which its CLI rewrites.
    fn backup_main(&self, plan: &ExportPlan, result: &mut PortResult) -> Result<(), PortError> {
        let Some(path) = &plan.claude_main else {
            return Ok(());
        };
        if let Ok(Some(found)) = read_if_exists(path, MAX_MAIN) {
            let backup = self.backup(path, &found.data, found.mode)?;
            result.backups.push(backup.display().to_string());
        }
        Ok(())
    }
}
