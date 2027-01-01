//! The command lines of a launch. Flags, their order and the quoting are what the CLI needs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kira_files::{Service, WriteOptions};
use kira_process::shell::quote;
use serde::Serialize;
use serde_json::Value;

use crate::claude::facts::APPEND_SYSTEM_PROMPT_FILE;
use crate::claude::hermetic;
use crate::error::AgentError;
use crate::headless::{ConfigScope, HeadlessSpec};
use crate::interactive::{InteractiveSpec, Launch};

const SETTINGS_CAP: u64 = 1 << 20;

fn quoted(path: &Path) -> String {
    quote(&path.to_string_lossy())
}

fn app_file<'a>(files: Option<&'a BTreeMap<String, PathBuf>>, role: &str) -> Option<&'a PathBuf> {
    files?.get(role).filter(|path| !path.as_os_str().is_empty())
}

fn setting_sources(spec: &HeadlessSpec) -> &'static str {
    if spec.isolated {
        return if spec.user_mcp.is_empty() { "" } else { "user" };
    }
    match (spec.config, spec.hermetic) {
        (ConfigScope::User, false) => "user",
        (ConfigScope::All, false) => "user,project,local",
        (ConfigScope::All, true) => hermetic::SOURCES,
        (ConfigScope::None, _) | (ConfigScope::User, true) => "",
    }
}

#[derive(Serialize)]
struct ServerName<'a> {
    #[serde(rename = "serverName")]
    name: &'a str,
}

/// What lets an isolated run load exactly the named servers. Project `.mcp.json` servers never
/// load, so a repository cannot supply the command behind a chosen name.
#[derive(Serialize)]
struct UserMcp<'a> {
    #[serde(rename = "disableAllHooks")]
    disable_all_hooks: bool,
    #[serde(rename = "allowedMcpServers")]
    allowed: Vec<ServerName<'a>>,
    #[serde(rename = "enableAllProjectMcpServers")]
    enable_all_project: bool,
    #[serde(rename = "enabledMcpjsonServers")]
    enabled_project: [&'a str; 0],
}

fn user_mcp_settings(spec: &HeadlessSpec) -> Result<String, AgentError> {
    let settings = UserMcp {
        disable_all_hooks: true,
        allowed: spec
            .grant_mcp
            .iter()
            .chain(&spec.user_mcp)
            .map(|name| ServerName { name })
            .collect(),
        enable_all_project: false,
        enabled_project: [],
    };
    serde_json::to_string(&settings).map_err(|error| AgentError::failed(error.to_string()))
}

/// Where the app settings and the user-server keys of an isolated run are written as one file.
fn merged_path(app: &Path) -> PathBuf {
    let text = app.to_string_lossy();
    let stem = text.strip_suffix(".json").unwrap_or(&text);
    PathBuf::from(format!("{stem}.isolated.json"))
}

/// The merged settings file of one run, removed on drop.
pub(super) struct Merged(PathBuf);

impl Drop for Merged {
    fn drop(&mut self) {
        if let Err(error) = Service::host().remove(&self.0) {
            tracing::warn!(scope = "harness", err = %error, "claude: merged settings left behind");
        }
    }
}

/// An isolated run with app settings and user servers takes one file, since a second `--settings`
/// is ignored. The user-server keys win.
pub(super) fn write_merged(spec: &HeadlessSpec) -> Result<Option<Merged>, AgentError> {
    let files = spec.app.as_ref().map(|app| &app.files);
    let Some(app) = app_file(files, "settings") else {
        return Ok(None);
    };
    if !spec.isolated || spec.user_mcp.is_empty() {
        return Ok(None);
    }
    let failed = |what: &str, error: String| AgentError::failed(format!("claude: {what}: {error}"));
    let (source, _) = Service::host()
        .read(app, SETTINGS_CAP)
        .map_err(|error| failed("read app settings", error.to_string()))?;
    let mut document: BTreeMap<String, Value> = serde_json::from_slice(&source)
        .map_err(|error| failed("app settings", error.to_string()))?;
    let extra: BTreeMap<String, Value> = serde_json::from_str(&user_mcp_settings(spec)?)
        .map_err(|error| failed("app settings", error.to_string()))?;
    document.extend(extra);
    let data =
        serde_json::to_vec(&document).map_err(|error| failed("app settings", error.to_string()))?;
    let path = merged_path(app);
    let guard = Merged(path.clone());
    Service::host_private()
        .write(&path, &data, &WriteOptions::default())
        .map_err(|error| failed("write merged settings", error.to_string()))?;
    Ok(Some(guard))
}

/// The shell text that execs `claude` under the login shell, matching the terminal's `PATH`.
pub(super) fn headless_script(spec: &HeadlessSpec) -> Result<String, AgentError> {
    let bin = spec
        .bin
        .as_ref()
        .map_or("claude".into(), |bin| bin.to_string_lossy());
    let mut words: Vec<String> = vec!["exec".to_owned()];
    if let Some(sandbox) = &spec.sandbox {
        words.extend(sandbox.words());
    }
    words.extend([&*bin, "-p", "--output-format", "stream-json", "--verbose"].map(str::to_owned));
    let mut flag = |name: &str, value: String| words.extend([name.to_owned(), value]);
    if spec.resume.is_empty() {
        flag("--session-id", quote(&spec.session_id));
    } else {
        flag("--resume", quote(&spec.resume));
    }
    for path in &spec.mcp_configs {
        flag("--mcp-config", quoted(path));
    }
    let files = spec.app.as_ref().map(|app| &app.files);
    if let Some(path) = app_file(files, "mcp") {
        flag("--mcp-config", quoted(path));
    }
    if !spec.model.is_empty() {
        flag("--model", quote(&spec.model));
    }
    if spec.max_budget_usd > 0.0 {
        flag("--max-budget-usd", spec.max_budget_usd.to_string());
    }
    if let Some(path) = &spec.context_file {
        flag(APPEND_SYSTEM_PROMPT_FILE, quoted(path));
    }
    flag("--setting-sources", quote(setting_sources(spec)));
    let settings = app_file(files, "settings");
    let merged = spec.isolated && !spec.user_mcp.is_empty();
    match settings {
        Some(path) if merged => flag("--settings", quoted(&merged_path(path))),
        Some(path) => flag("--settings", quoted(path)),
        None if merged => flag("--settings", quote(&user_mcp_settings(spec)?)),
        None => {}
    }
    if spec.isolated {
        if spec.user_mcp.is_empty() {
            words.push("--strict-mcp-config".to_owned());
        }
        words.extend(["--permission-prompts", "none"].map(str::to_owned));
    }
    if !spec.add_dirs.is_empty() {
        words.push("--add-dir".to_owned());
        words.extend(spec.add_dirs.iter().map(|dir| quoted(dir)));
    }
    if let Some(tools) = &spec.tools {
        words.extend(["--tools".to_owned(), quote(&tools.join(","))]);
    }
    for (name, tools) in [
        ("--allowedTools", &spec.allowed_tools),
        ("--disallowedTools", &spec.disallowed_tools),
    ] {
        if !tools.is_empty() {
            words.push(name.to_owned());
            words.extend(tools.iter().map(|tool| quote(tool)));
        }
    }
    Ok(words.join(" "))
}

/// The session id is chosen up front. Every extra word is quoted.
pub(super) fn interactive(spec: &InteractiveSpec) -> Launch {
    let bin = spec
        .bin
        .as_ref()
        .map_or("claude".into(), |bin| bin.to_string_lossy());
    let session = if spec.resume {
        "--resume"
    } else {
        "--session-id"
    };
    let mut words: Vec<String> = spec
        .sandbox
        .as_ref()
        .map(|sandbox| sandbox.words())
        .unwrap_or_default();
    words.extend([
        bin.into_owned(),
        session.to_owned(),
        quote(&spec.session_id),
    ]);
    let mut word = |text: &str| words.push(quote(text));
    for (name, value) in [("--model", &spec.model), ("--effort", &spec.effort)] {
        if !value.is_empty() {
            word(name);
            word(value);
        }
    }
    if spec.hermetic {
        word("--setting-sources");
        word(hermetic::SOURCES);
    }
    if let Some(path) = &spec.context_file {
        word(APPEND_SYSTEM_PROMPT_FILE);
        word(&path.to_string_lossy());
    }
    if !spec.disallowed_tools.is_empty() {
        word("--disallowedTools");
        spec.disallowed_tools.iter().for_each(|tool| word(tool));
    }
    let files = spec.app.as_ref().map(|app| &app.files);
    let configs: Vec<&PathBuf> = spec
        .mcp_config
        .iter()
        .chain(app_file(files, "mcp"))
        .collect();
    if !configs.is_empty() {
        word("--mcp-config");
        configs
            .iter()
            .for_each(|path| word(&path.to_string_lossy()));
    }
    if spec.mcp_config.is_some() {
        word("--allowedTools");
        spec.allowed_tools.iter().for_each(|tool| word(tool));
    }
    let mut launch = Launch {
        session_id: spec.session_id.clone(),
        add_dirs: spec.add_dirs.clone(),
        ..Launch::default()
    };
    if spec.hermetic {
        launch.env.extend(hermetic::env());
    }
    if let Some(app) = &spec.app {
        launch.env.extend(
            app.env
                .iter()
                .map(|(name, value)| (name.into(), value.into())),
        );
        if let Some(path) = app_file(files, "settings") {
            word("--settings");
            word(&path.to_string_lossy());
            launch.config_file = Some(path.clone());
        }
    }
    launch.command = words.join(" ");
    launch
}

/// `--` ends the flags, so a trailing list flag cannot take the prompt.
pub(super) fn with_prompt(command: &str, prompt: &str) -> String {
    format!("{command} -- {}", quote(prompt))
}
