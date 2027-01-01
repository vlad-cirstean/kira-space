//! The command lines of a launch, and the files and variables of a terminal session.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kira_files::{Service, WriteOptions};
use kira_process::run::Env;
use kira_process::shell::quote;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AgentError;
use crate::headless::{ConfigScope, HeadlessSpec};
use crate::interactive::{InteractiveSpec, Launch};
use crate::opencode::facts::{COMMAND, DEFAULT_MODEL, HERMETIC_ENV, LAYER_ENV};
use crate::opencode::hermetic::{EnvWords, config_home};
use crate::opencode::rules::{RuleSet, Rules, merge_rules, translate_rules};
use crate::opencode::settings::{Doc, MCP_ROLE};
use crate::provider::AppConfig;

const CONFIG_CAP: u64 = 1 << 20;

/// Which of the user's config layers a run loads.
#[derive(Clone, Copy)]
pub(super) struct Scope {
    pub user: bool,
    pub project: bool,
}

pub(super) fn scope_of(spec: &HeadlessSpec) -> Scope {
    if spec.isolated {
        return Scope {
            user: !spec.user_mcp.is_empty() && !spec.hermetic,
            project: false,
        };
    }
    Scope {
        user: spec.config != ConfigScope::None && !spec.hermetic,
        project: spec.config == ConfigScope::All,
    }
}

/// The shell text that execs `opencode run` under the login shell.
pub(super) fn headless_script(spec: &HeadlessSpec, words: EnvWords) -> String {
    let bin = spec
        .bin
        .as_ref()
        .map_or(COMMAND.into(), |bin| bin.to_string_lossy());
    let mut out = vec!["exec".to_owned()];
    out.extend(words.wrap(spec.sandbox.as_ref()));
    out.extend([&*bin, "run", "--format", "json"].map(str::to_owned));
    if !scope_of(spec).project {
        out.push("--pure".to_owned());
    }
    let mut flag = |name: &str, value: &str| out.extend([name.to_owned(), quote(value)]);
    if !spec.resume.is_empty() {
        flag("-s", &spec.resume);
    }
    if !spec.model.is_empty() && spec.model != DEFAULT_MODEL {
        flag("-m", &spec.model);
    }
    if !spec.dir.as_os_str().is_empty() {
        flag("--dir", &spec.dir.to_string_lossy());
    }
    out.join(" ")
}

pub(super) fn app_mcp_file(app: Option<&AppConfig>) -> Option<&PathBuf> {
    app?.files
        .get(MCP_ROLE)
        .filter(|path| !path.as_os_str().is_empty())
}

#[derive(Default, Serialize, Deserialize)]
struct Servers {
    #[serde(default)]
    mcp: BTreeMap<String, Value>,
}

/// Writes every file's servers to `dst` with mode 0600, later files winning a name. The write is
/// atomic, so `dst` may be one of `paths`.
pub(super) fn merge_mcp(dst: &Path, paths: &[PathBuf]) -> Result<(), AgentError> {
    let failed = |error: String| AgentError::failed(format!("opencode: mcp config: {error}"));
    let mut merged = Servers::default();
    for path in paths {
        let (data, _) = Service::host()
            .read(path, CONFIG_CAP)
            .map_err(|error| failed(error.to_string()))?;
        let found: Servers =
            serde_json::from_slice(&data).map_err(|error| failed(error.to_string()))?;
        merged.mcp.extend(found.mcp);
    }
    let data = serde_json::to_vec(&merged).map_err(|error| failed(error.to_string()))?;
    Service::host_private()
        .write(dst, &data, &WriteOptions::default())
        .map_err(|error| failed(error.to_string()))?;
    Ok(())
}

/// Beside the last config, named `<run>-app.merged.json`, so the sandbox's read allow and the
/// settings store's sweep both match it.
pub(super) fn merged_mcp_path(last: &Path) -> PathBuf {
    let name = last
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let stem = match name.rfind('-') {
        Some(at) if at > 0 => &name[..at],
        _ => &name,
    };
    last.with_file_name(format!("{stem}-app.merged.json"))
}

/// The config file of a terminal session: the grant, or the app's mcp file with the grant merged
/// in. A failed merge leaves the grant alone.
fn interactive_config(spec: &InteractiveSpec) -> Option<PathBuf> {
    let app = app_mcp_file(spec.app.as_ref());
    let (Some(app), Some(grant)) = (app, &spec.mcp_config) else {
        return spec.mcp_config.clone().or_else(|| app.cloned());
    };
    match merge_mcp(app, &[app.clone(), grant.clone()]) {
        Ok(()) => Some(app.clone()),
        Err(error) => {
            tracing::warn!(scope = "opencode", err = %error, "opencode: app MCP servers not applied");
            Some(grant.clone())
        }
    }
}

/// The `OPENCODE_PERMISSION` document, `None` when the launch needs none. The default permission
/// of a terminal session allows every tool (verified), so the allow list adds nothing.
fn interactive_permission(spec: &InteractiveSpec) -> Option<String> {
    let mut rules = Rules::new();
    if !spec.add_dirs.is_empty() {
        let mut dirs = RuleSet::default();
        for dir in &spec.add_dirs {
            let dir: PathBuf = dir.components().collect();
            dirs.add(&format!("{}/**", dir.display()), "allow");
        }
        rules.insert("external_directory".to_owned(), dirs);
    }
    match translate_rules(&spec.disallowed_tools, "deny") {
        Ok(deny) => merge_rules(&mut rules, deny),
        Err(error) => {
            tracing::warn!(scope = "opencode", err = %error, "opencode: tool denials not applied");
        }
    }
    if rules.is_empty() {
        return None;
    }
    serde_json::to_string(&rules).ok()
}

/// The inline config of a terminal session: the app's document with the context file and the brief
/// as `instructions`; `None` when there is neither.
fn interactive_content(spec: &InteractiveSpec) -> Result<Option<String>, AgentError> {
    let mut doc = match &spec.app {
        Some(app) => Doc::of_app(app)?,
        None => Doc::default(),
    };
    doc.instructions = [&spec.context_file, &spec.brief_file]
        .into_iter()
        .flatten()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let text = doc.encode()?;
    Ok((text != "{}").then_some(text))
}

fn variable(env: &mut Env, name: &str, value: impl Into<std::ffi::OsString>) {
    env.push((name.into(), value.into()));
}

/// A model is passed only when the spec names one, and never an effort. OpenCode assigns a new
/// session's id itself.
pub(super) fn interactive(spec: &InteractiveSpec) -> Launch {
    let bin = spec
        .bin
        .as_ref()
        .map_or(COMMAND.into(), |bin| bin.to_string_lossy());
    let mut launch = Launch::default();
    let mut flags = String::new();
    if spec.resume {
        flags = format!(" -s {}", quote(&spec.session_id));
        launch.session_id = spec.session_id.clone();
    }
    if !spec.model.is_empty() && spec.model != DEFAULT_MODEL {
        flags = format!("{flags} -m {}", quote(&spec.model));
    }
    if let Some(config) = interactive_config(spec) {
        variable(&mut launch.env, "OPENCODE_CONFIG", config);
    }
    if let Some(permission) = interactive_permission(spec) {
        variable(&mut launch.env, "OPENCODE_PERMISSION", permission);
    }
    if let Some(app) = &spec.app {
        for (name, value) in &app.env {
            variable(&mut launch.env, name, value);
        }
    }
    match interactive_content(spec) {
        Ok(Some(content)) => variable(&mut launch.env, "OPENCODE_CONFIG_CONTENT", content),
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(scope = "opencode", err = %error, "opencode: app settings not applied");
        }
    }
    let mut words = EnvWords::default();
    if spec.hermetic {
        let own: Vec<&str> = LAYER_ENV
            .into_iter()
            .filter(|layer| launch.env.iter().any(|(name, _)| name == layer))
            .collect();
        words.unset_layers(&own);
        if let Some(dir) = &spec.isolation_dir {
            words.set("XDG_CONFIG_HOME", config_home(dir).to_string_lossy());
        }
        words.set(HERMETIC_ENV.0, HERMETIC_ENV.1);
    }
    let mut command = words.wrap(spec.sandbox.as_ref());
    command.push(format!("{bin}{flags}"));
    launch.command = command.join(" ");
    launch
}

pub(super) fn with_prompt(command: &str, prompt: &str) -> String {
    format!("{command} --prompt {}", quote(prompt))
}
