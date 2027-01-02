//! The options document of a test build, as `flowharness/wireapp/testopts` writes it. A field with
//! no service to take it yet is accepted and has no effect.

use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const VARIABLE: &str = "KIRA_TEST_OPTIONS";
const VERSION: u64 = 1;

macro_rules! document {
    ($($name:ident { $($field:ident: $kind:ty,)* })*) => {
        $(
            #[derive(Debug, Default, Serialize, Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields, default)]
            pub(crate) struct $name {
                $(pub(crate) $field: $kind,)*
            }
        )*
    };
}

document! {
    Document {
        version: u64,
        secrets: String,
        user_env: String,
        phone: Phone,
        clocks: Clocks,
        limits: Limits,
        db_mcp: DbMcp,
        sandbox: Sandbox,
        code_hosts: CodeHosts,
        change_requests: ChangeRequests,
        docker: Docker,
        agents: Agents,
        runner: Runner,
        update: Update,
        wayland: bool,
        host_seams: HostSeams,
        upgrade: Upgrade,
    }
    Upgrade { stop_after: String, }
    Phone { network: String, assets: String, }
    Clocks {
        scheduler_start: Option<String>,
        tasks_start: Option<String>,
        phone_start: Option<String>,
    }
    Limits {
        tracker_grace_ms: Option<i64>,
        session_restore_window_ms: Option<i64>,
        task_request_wait_ms: Option<i64>,
        smart_timeout_ms: Option<i64>,
        schedule_timeout_ms: Option<i64>,
        notify_cooldown_ms: Option<i64>,
        mcp_list_ttl_ms: Option<i64>,
    }
    DbMcp {
        port: u16,
        approval_timeout_ms: Option<i64>,
        held_per_result_bytes: Option<u64>,
        held_total_bytes: Option<u64>,
        extra_limits: Vec<String>,
    }
    Sandbox { mode: String, dir: String, enforced: bool, }
    CodeHosts { github: String, azure: String, extra: Vec<String>, }
    ChangeRequests { sync: CrSync, watch: bool, }
    CrSync {
        enabled: bool,
        min_gap_ms: Option<i64>,
        checks_interval_ms: Option<i64>,
        backoff_initial_ms: Option<i64>,
        backoff_max_ms: Option<i64>,
        start_delay_ms: Option<i64>,
        focused_interval_ms: Option<i64>,
        blurred_interval_ms: Option<i64>,
        sweep_interval_ms: Option<i64>,
        continue_delay_ms: Option<i64>,
        page_cap: Option<u32>,
    }
    Docker { restore: Option<DockerRestore>, boot_probe: String, }
    DockerRestore { tick_ms: i64, grace_ms: i64, policy_wait_ms: i64, }
    Agents {
        providers: Vec<String>,
        claude_system_paths: Vec<String>,
    }
    Runner {
        source: String,
        home: String,
        version: String,
        stand_in: Option<StandIn>,
    }
    StandIn { state: String, work: String, }
    Update { running: String, server: String, asset: String, script: String, }
    HostSeams {
        editor: bool,
        image_clipboard: bool,
        keep_awake: bool,
        os_auth: bool,
        mcp_installer: bool,
        file_handlers: bool,
        window_focus: bool,
    }
}

impl Document {
    /// Refuses a name no program knows and a time that is none. An empty name is an absent one.
    fn check(&self) -> Result<(), String> {
        let one = |field: &str, value: &str, known: &[&str]| {
            if value.is_empty() || known.contains(&value) {
                Ok(())
            } else {
                Err(format!("{field}: unknown name `{value}`"))
            }
        };
        if !self.upgrade.stop_after.is_empty() {
            let points = kira_assembly::upgrade_points();
            let known: Vec<&str> = points.iter().map(String::as_str).collect();
            one("upgrade.stopAfter", &self.upgrade.stop_after, &known)?;
        }
        one("secrets", &self.secrets, &["insecure", "unavailable"])?;
        one("userEnv", &self.user_env, &["process", "login"])?;
        one("phone.network", &self.phone.network, &["loopback"])?;
        one("phone.assets", &self.phone.assets, &["stub"])?;
        one("sandbox.mode", &self.sandbox.mode, &["fake", "system"])?;
        one(
            "codeHosts.github",
            &self.code_hosts.github,
            &["path", "absent"],
        )?;
        one(
            "codeHosts.azure",
            &self.code_hosts.azure,
            &["absent", "host"],
        )?;
        one(
            "docker.bootProbe",
            &self.docker.boot_probe,
            &["absent", "host"],
        )?;
        for limit in &self.db_mcp.extra_limits {
            one(
                "dbMcp.extraLimits",
                limit,
                &["rows", "time", "browse", "big"],
            )?;
        }
        for provider in &self.agents.providers {
            one("agents.providers", provider, &["fake", "lean"])?;
        }
        let clocks = [
            ("clocks.schedulerStart", &self.clocks.scheduler_start),
            ("clocks.tasksStart", &self.clocks.tasks_start),
            ("clocks.phoneStart", &self.clocks.phone_start),
        ];
        for (field, time) in clocks {
            if let Some(time) = time {
                time.parse::<jiff::Timestamp>()
                    .map_err(|error| format!("{field}: {error}"))?;
            }
        }
        Ok(())
    }
}

fn parse(text: &[u8]) -> Result<Document, String> {
    let value: Value =
        serde_json::from_slice(text).map_err(|error| format!("document: {error}"))?;
    // Before the fields: another version may have others.
    if value.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(format!("version: not {VERSION}"));
    }
    let document: Document = serde_path_to_error::deserialize(value)
        .map_err(|error| format!("{}: {}", error.path(), error.inner()))?;
    document.check()?;
    Ok(document)
}

/// The document `KIRA_TEST_OPTIONS` names; the defaults without the variable.
pub(crate) fn read() -> Result<Document, String> {
    let Some(path) = std::env::var_os(VARIABLE) else {
        return Ok(Document::default());
    };
    fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text))
        .map_err(|why| format!("{VARIABLE}: {why}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Every field set.
    const SAMPLE: &str = include_str!("../testdata/options.json");

    #[test]
    fn the_sample_is_read_whole() {
        let document = parse(SAMPLE.as_bytes()).unwrap();
        let again = serde_json::to_value(document).unwrap();
        assert_eq!(again, serde_json::from_str::<Value>(SAMPLE).unwrap());
    }

    #[test]
    fn a_refusal_names_the_field() {
        assert!(parse(b"{").unwrap_err().starts_with("document: "));
        let cases = [
            (json!({ "version": 2, "new": 1 }), "version"),
            (json!({ "version": 1, "phone": { "port": 1 } }), "port"),
            (
                json!({ "version": 1, "dbMcp": { "extraLimits": ["rows", "all"] } }),
                "dbMcp.extraLimits",
            ),
            (
                json!({ "version": 1, "upgrade": { "stopAfter": "139" } }),
                "upgrade.stopAfter",
            ),
            (
                json!({ "version": 1, "clocks": { "tasksStart": "noon" } }),
                "clocks.tasksStart",
            ),
        ];
        for (document, field) in cases {
            let why = parse(document.to_string().as_bytes()).unwrap_err();
            assert!(why.contains(field), "{why}");
        }
    }
}
