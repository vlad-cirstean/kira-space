//! `sync.yaml`: read, checked and written. Only the service writes it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kira_config::{Decode, MAX_FILE_BYTES, Problem, RenderOptions, Rule, Schema};
use kira_files::{Kind, Service, WriteOptions};
use kira_messages::messages::catalog::backend as catalog;
use serde::{Deserialize, Serialize};

use crate::{address, modules};

/// The hidden sync folder under `<home>/config`. No module reads it.
pub const DIR: &str = ".sync";
pub const FILE: &str = "sync.yaml";
pub const DEFAULT_BRANCH: &str = "main";
pub const DEFAULT_FETCH_MINUTES: i64 = 30;
pub const MIN_FETCH_MINUTES: i64 = 5;
pub const MAX_FETCH_MINUTES: i64 = 1440;

const SCHEMA: &[u8] = include_bytes!("sync.schema.json");

pub fn config_root(home: &Path) -> PathBuf {
    home.join("config")
}

pub fn module_dir(home: &Path, module: &str) -> PathBuf {
    config_root(home).join(module)
}

pub fn sync_dir(home: &Path) -> PathBuf {
    config_root(home).join(DIR)
}

/// The one shared repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Repo {
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo: Option<Repo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetch_minutes: Option<i64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modules: BTreeMap<String, String>,
    /// Units this machine never applies, by module.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub deactivated: BTreeMap<String, Vec<String>>,
}

impl Settings {
    pub fn branch(&self) -> &str {
        match &self.repo {
            Some(repo) if !repo.branch.is_empty() => &repo.branch,
            _ => DEFAULT_BRANCH,
        }
    }

    pub fn minutes(&self) -> i64 {
        self.fetch_minutes.unwrap_or(DEFAULT_FETCH_MINUTES)
    }

    pub fn mode(&self, module: &str) -> &str {
        match self.modules.get(module) {
            Some(mode) if !mode.is_empty() => mode,
            _ => modules::default_mode(module),
        }
    }

    pub fn deactivated(&self, module: &str) -> BTreeSet<&str> {
        self.deactivated
            .get(module)
            .map(|list| list.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
}

fn problem(path: String, message: &str) -> Option<Problem> {
    Some(Problem {
        path,
        message: message.to_owned(),
        ..Problem::default()
    })
}

fn rules() -> Vec<Rule<Settings>> {
    vec![
        Rule {
            doc: "repo.url is https, ssh, scp-like or file and holds no credentials; repo.branch is a plain branch name.",
            check: Box::new(|settings: &Settings, _| {
                let repo = settings.repo.as_ref()?;
                if !address::valid_repo_url(&repo.url) {
                    return problem(
                        "/repo/url".to_owned(),
                        catalog::SPACE_CONFIG_SYNC_URL_INVALID_BODY.text(),
                    );
                }
                if !repo.branch.is_empty() && !address::valid_branch(&repo.branch) {
                    return problem(
                        "/repo/branch".to_owned(),
                        catalog::SPACE_CONFIG_SYNC_BRANCH_INVALID_BODY.text(),
                    );
                }
                None
            }),
        },
        Rule {
            doc: "fetch_minutes is 0 or 5 to 1440.",
            check: Box::new(|settings: &Settings, _| match settings.fetch_minutes {
                Some(n) if n != 0 && n < MIN_FETCH_MINUTES => problem(
                    "/fetch_minutes".to_owned(),
                    catalog::SPACE_CONFIG_SYNC_INTERVAL_INVALID_BODY.text(),
                ),
                _ => None,
            }),
        },
        Rule {
            doc: "Only agent, prompts and repos may be combined; repos is never shared whole-file.",
            check: Box::new(|settings: &Settings, _| {
                let (module, _) = settings
                    .modules
                    .iter()
                    .find(|(module, mode)| !modules::valid_mode(module, mode))?;
                problem(
                    format!("/modules/{module}"),
                    catalog::SPACE_CONFIG_SYNC_MODE_INVALID_BODY.text(),
                )
            }),
        },
    ]
}

static DECODER: LazyLock<Result<Schema<Settings>, String>> =
    LazyLock::new(|| Schema::new(SCHEMA, rules()).map_err(|error| error.to_string()));

/// A file's bytes as settings.
pub fn decode(text: &[u8]) -> Result<Settings, String> {
    let schema = DECODER.as_ref().map_err(Clone::clone)?;
    schema
        .decode(FILE, text)
        .map_err(|p| format!("configsync: {FILE} line {}: {}", p.line, p.message))
}

/// A missing file is no repository.
pub fn load(home: &Path) -> Result<Settings, String> {
    match Service::host().read(&sync_dir(home).join(FILE), MAX_FILE_BYTES as u64) {
        Ok((bytes, _)) => decode(&bytes),
        Err(error) if error.kind() == Kind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.to_string()),
    }
}

/// The file's text: empty module lists are dropped and the others sorted.
pub fn encode(settings: &Settings) -> Result<String, String> {
    let mut out = settings.clone();
    out.deactivated.retain(|_, list| !list.is_empty());
    for list in out.deactivated.values_mut() {
        list.sort();
    }
    kira_config::render(&out, &RenderOptions::default()).map_err(|error| error.to_string())
}

pub fn save(home: &Path, settings: &Settings) -> Result<(), String> {
    write_sync(home, FILE, &encode(settings)?)
}

/// Replaces one file of the sync folder whole.
pub(crate) fn write_sync(home: &Path, name: &str, text: &str) -> Result<(), String> {
    Service::host()
        .write(
            &sync_dir(home).join(name),
            text.as_bytes(),
            &WriteOptions::default(),
        )
        .map(drop)
        .map_err(|error| error.to_string())
}
