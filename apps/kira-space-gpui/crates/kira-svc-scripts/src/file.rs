//! A run file: its shape in YAML, its id and its conversion to and from [`Fields`].

use std::collections::BTreeMap;
use std::sync::LazyLock;

use kira_base::palette;
use kira_config::RenderOptions;
use kira_wire::StringList;
use kira_wire::scripts::{McpAccess, McpChoice, Param, Schedule, Smart};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::env_binding;
use crate::mcp;
use crate::model::{Fields, KIND_SMART, NO_COLOR};

pub const FILE_EXT: &str = ".yaml";

const FILE_HEADER: &str = "Kira run. Options: AGENTS.md in this folder.";

/// A valid run id and file stem. Lowercase UUIDs fit, so migrated ids keep their stems.
static ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^[a-z0-9][a-z0-9_-]{0,79}$").ok());

pub fn valid_id(id: &str) -> bool {
    ID.as_ref().is_some_and(|re| re.is_match(id))
}

pub fn file_name(id: &str) -> String {
    format!("{id}{FILE_EXT}")
}

/// The run id of a file name, when it is a valid id.
pub fn stem_of(file: &str) -> Option<&str> {
    let id = file.strip_suffix(FILE_EXT).unwrap_or(file);
    valid_id(id).then_some(id)
}

/// A name as a file stem: lowercase, runs of other characters become `-`, at most 60.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        // Go lowers rune by rune, so one character never becomes two.
        let c = c.to_lowercase().next().unwrap_or(c);
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let mut out = out.trim_matches('-');
    if out.len() > 60 {
        out = out[..60].trim_matches('-');
    }
    if out.is_empty() { "run" } else { out }.to_owned()
}

fn off(value: &bool) -> bool {
    !*value
}

/// The config of one run, snake_case in YAML; the id is the file stem. The field order is the
/// order a file is written in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prompt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub collection: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub dir: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(skip_serializing_if = "off")]
    pub use_ade_dir: bool,
    /// Off (absent), active or an environment id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub environment: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<FileParam>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smart: Option<FileSmart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<FileSchedule>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<FileMcpAccess>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileParam {
    pub name: String,
    pub r#type: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "no_values")]
    pub default: StringList,
    #[serde(skip_serializing_if = "off")]
    pub required: bool,
    #[serde(skip_serializing_if = "off")]
    pub secret: bool,
}

fn no_values(list: &StringList) -> bool {
    list.0.is_empty()
}

fn zero(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSmart {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "zero")]
    pub max_budget_usd: f64,
    #[serde(skip_serializing_if = "off")]
    pub no_cost_cap: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timeout: String,
    /// An empty list is written, an absent one is not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bash_patterns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<FileMcp>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileMcp {
    pub server: String,
    #[serde(skip_serializing_if = "off")]
    pub all_tools: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
}

/// The schedule in a file; the task and branch of a Space run are state, not config.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSchedule {
    pub cron: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timezone: String,
    pub enabled: bool,
    pub confirm: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timeout: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, StringList>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileMcpAccess {
    #[serde(skip_serializing_if = "off")]
    pub enabled: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub run: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mode: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timeout: String,
}

impl File {
    /// The shape the checks take. A command beside a prompt is the rule's job.
    pub fn fields(&self) -> Fields {
        Fields {
            name: self.name.clone(),
            command: if self.kind == KIND_SMART {
                self.prompt.clone()
            } else {
                self.command.clone()
            },
            working_dir: self.path.clone(),
            dir_mode: self.dir.clone(),
            color: palette::normalize(&self.color).to_owned(),
            collection: self.collection.clone(),
            kind: self.kind.clone(),
            params: self.params.iter().map(FileParam::param).collect(),
            smart: self.smart.as_ref().map(FileSmart::smart),
            use_ade_dir: self.use_ade_dir,
            environment: self.environment.clone(),
            schedule: self.schedule.as_ref().map(FileSchedule::schedule),
            mcp: self.mcp.as_ref().map(|m| McpAccess {
                enabled: m.enabled,
                description: m.description.clone(),
                run: m.run.clone(),
                mode: m.mode.clone(),
                timeout: m.timeout.clone(),
            }),
        }
    }

    /// The file of checked fields; a field at its default is left out.
    pub fn of(fields: &Fields) -> Self {
        let mut out = Self {
            name: fields.name.clone(),
            kind: fields.kind.clone(),
            collection: fields.collection.clone(),
            dir: fields.dir_mode.clone(),
            path: fields.working_dir.clone(),
            use_ade_dir: fields.use_ade_dir,
            params: fields.params.iter().map(FileParam::of).collect(),
            smart: fields.smart.as_ref().map(FileSmart::of),
            schedule: fields.schedule.as_ref().map(FileSchedule::of),
            mcp: fields.mcp.as_ref().and_then(FileMcpAccess::of),
            ..Self::default()
        };
        if fields.environment != env_binding::OFF {
            out.environment.clone_from(&fields.environment);
        }
        if !fields.color.is_empty() && fields.color != NO_COLOR {
            out.color.clone_from(&fields.color);
        }
        if fields.kind == KIND_SMART {
            out.prompt.clone_from(&fields.command);
        } else {
            out.command.clone_from(&fields.command);
        }
        out
    }

    /// The file's text.
    pub fn render(&self) -> serde_json::Result<String> {
        let options = RenderOptions {
            header: FILE_HEADER,
            ..RenderOptions::default()
        };
        kira_config::render(self, &options)
    }
}

impl FileParam {
    fn param(&self) -> Param {
        Param {
            name: self.name.clone(),
            r#type: self.r#type.clone(),
            options: self.options.clone(),
            default: self.default.0.clone(),
            required: self.required,
            secret: self.secret,
        }
    }

    fn of(param: &Param) -> Self {
        Self {
            name: param.name.clone(),
            r#type: param.r#type.clone(),
            options: param.options.clone(),
            default: StringList(param.default.clone()),
            required: param.required,
            secret: param.secret,
        }
    }
}

impl FileSmart {
    fn smart(&self) -> Smart {
        Smart {
            model: self.model.clone(),
            max_budget_usd: self.max_budget_usd,
            no_cost_cap: self.no_cost_cap,
            timeout: self.timeout.clone(),
            tools: self.tools.clone().unwrap_or_default(),
            bash_patterns: self.bash_patterns.clone(),
            mcp: self
                .mcp
                .iter()
                .map(|m| McpChoice {
                    server: m.server.clone(),
                    all_tools: m.all_tools,
                    tools: m.tools.clone(),
                })
                .collect(),
        }
    }

    fn of(smart: &Smart) -> Self {
        Self {
            model: smart.model.clone(),
            max_budget_usd: smart.max_budget_usd,
            no_cost_cap: smart.no_cost_cap,
            timeout: smart.timeout.clone(),
            tools: Some(smart.tools.clone()),
            bash_patterns: smart.bash_patterns.clone(),
            mcp: smart
                .mcp
                .iter()
                .map(|m| FileMcp {
                    server: m.server.clone(),
                    all_tools: m.all_tools,
                    tools: m.tools.clone(),
                })
                .collect(),
        }
    }
}

impl FileSchedule {
    fn schedule(&self) -> Schedule {
        Schedule {
            cron: self.cron.clone(),
            timezone: self.timezone.clone(),
            enabled: self.enabled,
            confirm: self.confirm,
            timeout: self.timeout.clone(),
            params: self
                .params
                .iter()
                .map(|(name, values)| (name.clone(), values.0.clone()))
                .collect(),
            ..Schedule::default()
        }
    }

    fn of(schedule: &Schedule) -> Self {
        Self {
            cron: schedule.cron.clone(),
            timezone: schedule.timezone.clone(),
            enabled: schedule.enabled,
            confirm: schedule.confirm,
            timeout: schedule.timeout.clone(),
            params: schedule
                .params
                .iter()
                .map(|(name, values)| (name.clone(), StringList(values.clone())))
                .collect(),
        }
    }
}

impl FileMcpAccess {
    fn of(access: &McpAccess) -> Option<Self> {
        if mcp::is_zero(access) {
            return None;
        }
        let unless = |value: &str, default: &str| {
            if value == default {
                String::new()
            } else {
                value.to_owned()
            }
        };
        Some(Self {
            enabled: access.enabled,
            description: access.description.clone(),
            run: unless(&access.run, mcp::RUN_PROMPT),
            mode: unless(&access.mode, mcp::MODE_SHORT),
            timeout: access.timeout.clone(),
        })
    }
}
