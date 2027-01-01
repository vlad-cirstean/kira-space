//! The settings from their stored rows: defaults, each row over them.

use std::collections::BTreeMap;

use kira_wire::{Json, execcmd, execrules, model};

use crate::chord::valid_capture_hotkey;
use crate::leaves::{Leaves, leaf, leaf_valid, parse};
use crate::validate;

const DEFAULT_PROVIDER: &str = "claude";
pub(crate) const DEFAULT_CAPTURE_HOTKEY: &str = "CmdOrCtrl+Shift+K";

const EXEC_RULES: &str = "dbMcp.execRules";
const EXEC_DEFAULTS: &str = "dbMcp.execDefaults";
const EXEC_REVIEW: &str = "dbMcp.execReview";

/// The exec rows as stored. The Go program compiles them, so they travel to it unread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExecRows {
    pub(crate) rules: Option<String>,
    pub(crate) defaults: Option<String>,
    pub(crate) review: Option<String>,
}

/// The stored JSON, `absent` when there is no row and `null` when it is no JSON.
pub(crate) fn raw_json(row: Option<&str>, absent: Json) -> Json {
    match row {
        Some(text) => serde_json::from_str(text).unwrap_or(Json::Null),
        None => absent,
    }
}

/// The rows decoded, before the Go program's verdict on the exec rules.
#[derive(Debug)]
pub(crate) struct Stored {
    pub(crate) settings: model::Settings,
    pub(crate) exec: ExecRows,
}

impl Stored {
    /// Rules or defaults that only the Go program can judge.
    pub(crate) fn needs_check(&self) -> bool {
        let db = &self.settings.db_mcp;
        !db.exec_rules_invalid && (!db.exec_rules.is_empty() || !db.exec_defaults.is_empty())
    }
}

pub(crate) fn decode(rows: &Leaves) -> Stored {
    let mut settings = defaults();
    read_appearance(rows, &mut settings.appearance);
    read_git(rows, &mut settings.git);
    read_ade(rows, &mut settings.ade);
    read_mobile(rows, &mut settings.mobile);
    leaf(rows, "capture.enabled", &mut settings.capture.enabled);
    leaf_valid(rows, "capture.hotkey", &mut settings.capture.hotkey, |v| {
        valid_capture_hotkey(v)
    });
    read_agent(rows, &mut settings.agent);

    let advanced = &mut settings.advanced;
    leaf_valid(
        rows,
        "advanced.gitLogLevel",
        &mut advanced.git_log_level,
        |v| validate::log_level(v),
    );
    leaf(rows, "advanced.notifyPrompts", &mut advanced.notify_prompts);
    leaf_valid(
        rows,
        "advanced.opLogRetentionDays",
        &mut advanced.op_log_retention_days,
        |v| validate::OP_LOG_RETENTION_DAYS.contains(v),
    );
    leaf_valid(
        rows,
        "advanced.expensiveQueryRows",
        &mut advanced.expensive_query_rows,
        |v| validate::EXPENSIVE_QUERY_ROWS.contains(v),
    );
    leaf_valid(
        rows,
        "data.defaultPageSize",
        &mut settings.data.default_page_size,
        |v| validate::page_size(*v),
    );
    leaf_valid(
        rows,
        "cache.l2BudgetMb",
        &mut settings.cache.l2_budget_mb,
        |v| validate::L2_BUDGET_MB.contains(v),
    );
    read_api(rows, &mut settings.api);
    read_db_mcp(rows, &mut settings.db_mcp);

    let row = |key: &str| rows.get(key).cloned();
    Stored {
        settings,
        exec: ExecRows {
            rules: row(EXEC_RULES),
            defaults: row(EXEC_DEFAULTS),
            review: row(EXEC_REVIEW),
        },
    }
}

fn read_appearance(rows: &Leaves, into: &mut model::Appearance) {
    leaf(rows, "appearance.fontFamily", &mut into.font_family);
    leaf(rows, "appearance.fontSize", &mut into.font_size);
    leaf_valid(rows, "appearance.rowDensity", &mut into.row_density, |v| {
        validate::row_density(v)
    });
    leaf(rows, "appearance.wordWrap", &mut into.word_wrap);
    leaf(rows, "appearance.rowColoring", &mut into.row_coloring);
    leaf(rows, "appearance.inlineBlame", &mut into.inline_blame);
    leaf_valid(rows, "appearance.dateFormat", &mut into.date_format, |v| {
        validate::date_format(v)
    });
}

fn read_git(rows: &Leaves, into: &mut model::GitSettings) {
    leaf(rows, "git.protectedBranches", &mut into.protected_branches);
    leaf_valid(
        rows,
        "git.fetchAutoIntervalMinutes",
        &mut into.fetch_auto_interval_minutes,
        |v| validate::FETCH_AUTO_INTERVAL_MINUTES.contains(v),
    );
    leaf(rows, "git.path", &mut into.git_path);
    leaf_valid(rows, "git.graphFontSize", &mut into.graph_font_size, |v| {
        validate::GRAPH_FONT_SIZE.contains(v)
    });
}

fn read_ade(rows: &Leaves, into: &mut model::AdeSettings) {
    leaf_valid(rows, "ade.historyDays", &mut into.history_days, |v| {
        validate::HISTORY_DAYS.contains(v)
    });
    leaf_valid(rows, "ade.offDays", &mut into.off_days, |v| {
        validate::date_list(v)
    });
    leaf_valid(
        rows,
        "ade.workWeekendDays",
        &mut into.work_weekend_days,
        |v| validate::date_list(v),
    );
    leaf_valid(rows, "ade.workdayHours", &mut into.workday_hours, |v| {
        validate::WORKDAY_HOURS.contains(v)
    });
    leaf_valid(rows, "ade.spanDayShare", &mut into.span_day_share, |v| {
        validate::SPAN_DAY_SHARE.contains(v)
    });
    leaf_valid(
        rows,
        "ade.headlessSettingSources",
        &mut into.headless_setting_sources,
        |v| validate::setting_sources(v),
    );
}

fn read_mobile(rows: &Leaves, into: &mut model::MobileSettings) {
    leaf(rows, "mobile.enabled", &mut into.enabled);
    leaf_valid(rows, "mobile.port", &mut into.port, |v| {
        validate::MOBILE_PORT.contains(v)
    });
    leaf(rows, "mobile.agentInput", &mut into.agent_input);
}

fn read_agent(rows: &Leaves, into: &mut model::AgentSettings) {
    leaf_valid(rows, "agent.provider", &mut into.provider, |v| {
        validate::provider_id(v)
    });
    for (key, slot) in [
        ("agent.hermetic", &mut into.hermetic),
        (
            "agent.keepAwakeWithAgents",
            &mut into.keep_awake_with_agents,
        ),
        ("agent.notifyEnabled", &mut into.notify_enabled),
        ("agent.notifyOnFinished", &mut into.notify_on_finished),
        ("agent.notifyOnNeedsInput", &mut into.notify_on_needs_input),
        ("agent.notifyOnRunEnded", &mut into.notify_on_run_ended),
        (
            "agent.notifyIncludeMessage",
            &mut into.notify_include_message,
        ),
        ("agent.usageEnabled", &mut into.usage_enabled),
        ("agent.stopGate", &mut into.stop_gate),
        ("agent.confirmTaskCreate", &mut into.confirm_task_create),
        ("agent.stepAgentsSpawn", &mut into.step_agents_spawn),
    ] {
        leaf(rows, key, slot);
    }
}

fn read_api(rows: &Leaves, into: &mut model::ApiSettings) {
    leaf_valid(rows, "api.httpVersion", &mut into.http_version, |v| {
        validate::http_version(v)
    });
    leaf_valid(
        rows,
        "api.requestTimeoutMs",
        &mut into.request_timeout_ms,
        |v| validate::REQUEST_TIMEOUT_MS.contains(v),
    );
    leaf_valid(rows, "api.maxResponseMb", &mut into.max_response_mb, |v| {
        validate::MAX_RESPONSE_MB.contains(v)
    });
    leaf(rows, "api.sslVerify", &mut into.ssl_verify);
    leaf(rows, "api.followRedirects", &mut into.follow_redirects);
    leaf_valid(rows, "api.maxRedirects", &mut into.max_redirects, |v| {
        validate::MAX_REDIRECTS.contains(v)
    });
    leaf(rows, "api.disableCookieJar", &mut into.disable_cookie_jar);
}

fn read_db_mcp(rows: &Leaves, into: &mut model::DbMcpSettings) {
    leaf(rows, "dbMcp.serverEnabled", &mut into.server_enabled);
    leaf(rows, "dbMcp.previewResponses", &mut into.preview_responses);
    leaf(rows, "dbMcp.focusOnApproval", &mut into.focus_on_approval);
    leaf(rows, "dbMcp.execTool", &mut into.exec_tool);
    leaf_valid(
        rows,
        "dbMcp.keptRetentionMinutes",
        &mut into.kept_retention_minutes,
        |v| validate::KEPT_RETENTION_MINUTES.contains(v),
    );
    read_exec_rules(rows, into);
    leaf(rows, EXEC_REVIEW, &mut into.exec_review);
    read_exec_unknown(rows, into);
}

/// Fails closed: rules that do not decode would fall back to an empty default, allowing
/// everything.
fn read_exec_rules(rows: &Leaves, into: &mut model::DbMcpSettings) {
    let rules = rows
        .get(EXEC_RULES)
        .map(|raw| serde_json::from_str::<Option<Vec<execrules::Rule>>>(raw))
        .transpose();
    let defaults = match &rules {
        Ok(_) => rows
            .get(EXEC_DEFAULTS)
            .map(|raw| serde_json::from_str::<Option<BTreeMap<String, execcmd::Levels>>>(raw))
            .transpose(),
        Err(_) => Ok(None),
    };
    match (rules, defaults) {
        (Ok(rules), Ok(defaults)) => {
            into.exec_rules = rules.flatten().unwrap_or_default();
            into.exec_defaults = defaults.flatten().unwrap_or_default();
        }
        (Err(error), _) | (_, Err(error)) => {
            warn_exec_rules(&error);
            into.exec_rules_invalid = true;
        }
    }
}

pub(crate) fn warn_exec_rules(error: &dyn std::fmt::Display) {
    tracing::warn!(
        scope = "settings",
        err = %error,
        "settings: dbMcp.execRules or execDefaults unreadable, refusing exec and API requests"
    );
}

/// Fails closed: unreadable reads as deny, absent as allow.
fn read_exec_unknown(rows: &Leaves, into: &mut model::DbMcpSettings) {
    if !rows.contains_key("dbMcp.execUnknown") {
        return;
    }
    match parse::<String>(rows, "dbMcp.execUnknown") {
        Some(value) if validate::exec_unknown(&value) => into.exec_unknown = value,
        _ => {
            tracing::warn!(
                scope = "settings",
                "settings: dbMcp.execUnknown unreadable, denying commands outside the exec subset"
            );
            into.exec_unknown = "deny".to_owned();
        }
    }
}

pub(crate) fn defaults() -> model::Settings {
    model::Settings {
        appearance: model::Appearance {
            font_family: "Menlo, monospace".to_owned(),
            font_size: 12,
            row_density: "comfortable".to_owned(),
            word_wrap: true,
            row_coloring: true,
            inline_blame: true,
            date_format: "relative".to_owned(),
        },
        advanced: model::AdvancedSettings {
            git_log_level: "info".to_owned(),
            notify_prompts: true,
            op_log_retention_days: 30,
            expensive_query_rows: 100_000,
        },
        git: model::GitSettings {
            protected_branches: ["main", "master", "release/*"].map(str::to_owned).to_vec(),
            fetch_auto_interval_minutes: 0,
            git_path: String::new(),
            graph_font_size: 0,
        },
        ade: model::AdeSettings {
            history_days: 14,
            off_days: Vec::new(),
            work_weekend_days: Vec::new(),
            workday_hours: 6.0,
            span_day_share: 0.5,
            headless_setting_sources: "all".to_owned(),
        },
        mobile: model::MobileSettings {
            enabled: false,
            port: 7790,
            agent_input: false,
        },
        capture: model::CaptureSettings {
            enabled: true,
            hotkey: DEFAULT_CAPTURE_HOTKEY.to_owned(),
        },
        agent: model::AgentSettings {
            provider: DEFAULT_PROVIDER.to_owned(),
            hermetic: false,
            keep_awake_with_agents: false,
            notify_enabled: true,
            notify_on_finished: true,
            notify_on_needs_input: true,
            notify_on_run_ended: true,
            notify_include_message: true,
            usage_enabled: true,
            stop_gate: false,
            confirm_task_create: false,
            step_agents_spawn: true,
        },
        data: model::DataSettings {
            default_page_size: 100,
        },
        cache: model::CacheSettings { l2_budget_mb: 64 },
        api: model::ApiSettings {
            http_version: "2".to_owned(),
            request_timeout_ms: 0,
            max_response_mb: 5,
            ssl_verify: true,
            follow_redirects: true,
            max_redirects: 10,
            disable_cookie_jar: true,
        },
        db_mcp: model::DbMcpSettings {
            server_enabled: false,
            preview_responses: false,
            focus_on_approval: true,
            exec_rules: Vec::new(),
            exec_defaults: BTreeMap::new(),
            exec_review: BTreeMap::new(),
            exec_rules_invalid: false,
            kept_retention_minutes: 60,
            exec_tool: false,
            exec_unknown: "allow".to_owned(),
        },
    }
}
