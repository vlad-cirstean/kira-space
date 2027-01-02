//! Which push channel renews which keys: the one table, taken from the web's `on…` handlers.

use gpui::App;
use kira_backend::message::Event;
use kira_wire::Json;
use kira_wire::channels as w;

use crate::client::Client;
use crate::gate;
use crate::key::Prefix;

/// A channel and the key prefixes its event marks stale. A prefix is a service (`"TabsService"`) or
/// one method (`"TabsService.List"`).
pub struct Route {
    pub channel: &'static str,
    pub renews: &'static [&'static str],
}

const fn route(channel: &'static str, renews: &'static [&'static str]) -> Route {
    Route { channel, renews }
}

pub const ROUTES: &[Route] = &[
    route(w::SETTINGS_CHANGED.name(), &["SettingsService"]),
    route(w::LAYOUT_CHANGED.name(), &["LayoutService"]),
    route(
        w::CONNECTIONS_CHANGED.name(),
        &[
            "ConnectionsService.List",
            "ConnectionsService.SecretsStatus",
        ],
    ),
    route(w::CONNECTION_STATE.name(), &["ConnectionsService.States"]),
    route(
        w::CONNECTION_CONFIG_CHANGED.name(),
        &["ConnectionConfigService"],
    ),
    route(w::CONNECTION_FILTERS_CHANGED.name(), &["FiltersService"]),
    route(w::FILTER_HISTORY_CHANGED.name(), &["FiltersService"]),
    route(w::CONNECTION_METADATA_INVALIDATED.name(), &["TreeService"]),
    route(w::SCHEMA_CHANGED.name(), &["SchemaService"]),
    route(w::SAVED_QUERIES_CHANGED.name(), &["QueriesService"]),
    route(w::MASK_RULES_CHANGED.name(), &["MaskRulesService"]),
    route(w::KEPT_CHANGED.name(), &["KeptVarsService"]),
    route(w::LLM_PROMPTS_CHANGED.name(), &["LlmPromptsService"]),
    route(w::PROMPTS_CHANGED.name(), &["PromptsService.List"]),
    route(w::APPROVALS_CHANGED.name(), &["ApprovalsService"]),
    route(w::HOSTS_CHANGED.name(), &["HostsService"]),
    route(w::ENVIRONMENTS_CHANGED.name(), &["EnvironmentsService"]),
    route(
        w::API_DATA_CHANGED.name(),
        &["CollectionsService", "ApiConfigService"],
    ),
    route(w::CONFIG_SYNC_CHANGED.name(), &["ConfigSyncService.Status"]),
    route(w::AGENT_SETTINGS_CHANGED.name(), &["AgentSettingsService"]),
    route(w::AGENT_CONTEXT_CHANGED.name(), &["AgentContextService"]),
    route(w::AGENT_USAGE.name(), &["AgentUsageService"]),
    route(w::AGENT_SESSIONS.name(), &["TerminalService.AgentSessions"]),
    route(w::CUSTOM_SCRIPTS_CHANGED.name(), &["CustomScriptsService"]),
    route(w::SCRIPT_RUNS_CHANGED.name(), &["ScriptRunsService"]),
    route(w::REPO_CONFIG_CHANGED.name(), &["RepoConfigService"]),
    route(w::MOBILE_DEVICES.name(), &["MobileAccessService"]),
    route(w::MOBILE_PAIRING.name(), &["MobileAccessService"]),
    route(w::MOBILE_STATUS.name(), &["MobileAccessService"]),
    route(
        w::MOBILE_TERMINALS.name(),
        &["MobileAccessService.TerminalHolds"],
    ),
    route(w::DOCKER_CHANGED.name(), &["DockerService"]),
    route(w::DOCKER_STATUS.name(), &["DockerService.Status"]),
    route(w::DOCKER_RESTORE.name(), &["DockerService.RestoreState"]),
    route(w::GIT_REPO_CHANGED.name(), &["GitService"]),
    route(w::GIT_REPO_SETTINGS_CHANGED.name(), &["GitService"]),
    route(w::KEEP_AWAKE_CHANGED.name(), &["KeepAwakeService.Status"]),
    route(
        w::WINDOWS_CHANGED.name(),
        &["TabsService.Targets", "WindowsService"],
    ),
    route(w::TABS_INBOUND.name(), &["TabsService.Inbound"]),
    route(
        w::OPENED_FILES_ARRIVED.name(),
        &["OpenedFilesService.Pending"],
    ),
    route(
        w::ADETASK_BOARD.name(),
        &[
            "AdeTaskService.Board",
            "AdeTaskService.Timeline",
            "AdeTaskService.PanelForward",
            "AdeTaskService.ChangeRequests",
            "AdeTaskService.History",
            "AdeTaskService.Handovers",
            "AdeTaskService.Artifacts",
            "AdeTaskService.TaskProofs",
        ],
    ),
    route(w::ADETASK_REPOS.name(), &["AdeTaskService"]),
    route(w::ADETASK_SESSIONS.name(), &["AdeTaskService"]),
    route(w::ADETASK_WORKFLOWS.name(), &["AdeTaskService"]),
    route(w::ADETASK_REVIEW.name(), &["AdeTaskService"]),
    route(w::ADETASK_REVIEW_AGENT.name(), &["AdeTaskService"]),
    route(w::ADETASK_DB_AUDIT.name(), &["AdeTaskService.DbAudit"]),
    route(
        w::PROOF_CHANGED.name(),
        &["ProofService", "AdeTaskService.TaskProofs"],
    ),
    route(w::CAPTURE_STATUS.name(), &["CaptureService.Status"]),
    route(w::OP_BATCH.name(), &["OpsService.Recent"]),
    route(w::OP_UPDATE.name(), &["OpsService.Recent"]),
];

const STREAM: &str = "pushed data the owner reads as it arrives; nothing cached to renew";
const COMMAND: &str = "a menu or window command the app acts on; no cached call";
const SESSION: &str = "state of one open session; its owner reads it, no cached call";

/// Channels that renew no key, each with its reason.
pub const UNROUTED: &[(&str, &str)] = &[
    (w::ADETASK_FILES_OPEN.name(), COMMAND),
    (w::ADETASK_LOG.name(), STREAM),
    (w::ADETASK_OPEN_SESSION.name(), COMMAND),
    (w::AGENT_EVENT.name(), STREAM),
    (w::AGENT_REVEAL_SCRIPT_RUN.name(), COMMAND),
    (w::AGENT_REVEAL_TASK.name(), COMMAND),
    (w::AGENT_REVEAL_TERMINAL.name(), COMMAND),
    (w::APP_FLUSH_BEFORE_CLOSE.name(), COMMAND),
    (w::APP_METRICS.name(), STREAM),
    (w::CAPTURE_ITEM.name(), STREAM),
    (w::CODE_SEARCH.name(), STREAM),
    (w::DOCKER_EXEC.name(), STREAM),
    (w::DOCKER_LOGS.name(), STREAM),
    (w::DOCKER_STATS.name(), STREAM),
    (w::ENGINE_STATE.name(), SESSION),
    (w::GIT_AUTO_FETCH_CHANGED.name(), SESSION),
    (w::GIT_CREDENTIAL.name(), SESSION),
    (w::GIT_REMOTE_PROGRESS.name(), STREAM),
    (w::GRPC_CALL.name(), STREAM),
    (w::MENU_API_ENVIRONMENTS.name(), COMMAND),
    (w::MENU_CHECK_FOR_UPDATES.name(), COMMAND),
    (w::MENU_COMMAND_PALETTE.name(), COMMAND),
    (w::MENU_IMPORT.name(), COMMAND),
    (w::MENU_IMPORT_DATA_GRIP.name(), COMMAND),
    (w::MENU_IMPORT_POSTMAN.name(), COMMAND),
    (w::MENU_NEW.name(), COMMAND),
    (w::MENU_NEW_ALTERNATE.name(), COMMAND),
    (w::MENU_NEW_CONNECTION.name(), COMMAND),
    (w::MENU_NEW_REQUEST.name(), COMMAND),
    (w::MENU_OPEN_SETTINGS.name(), COMMAND),
    (w::MENU_REVIEW_CODE.name(), COMMAND),
    (w::MENU_TAB_CLOSE.name(), COMMAND),
    (w::MENU_TAB_NEXT.name(), COMMAND),
    (w::MENU_TAB_PREV.name(), COMMAND),
    (w::MENU_TOGGLE_OPERATIONS_PANEL.name(), COMMAND),
    (w::MENU_TOGGLE_PROJECT_PANEL.name(), COMMAND),
    (w::MENU_VIEW_FIND.name(), COMMAND),
    (w::MENU_VIEW_FORMAT.name(), COMMAND),
    (w::MENU_VIEW_REFRESH.name(), COMMAND),
    (w::MENU_VIEW_RUN.name(), COMMAND),
    (w::MENU_VIEW_RUN_ALL.name(), COMMAND),
    (w::MOBILE_OPEN_LAUNCH.name(), COMMAND),
    (w::PROMPTS_REVEAL.name(), COMMAND),
    (w::SCRIPT_RUN_LOG_APPENDED.name(), STREAM),
    (w::TERMINAL_DATA.name(), STREAM),
    (w::WINDOW_CLOSE_HELD.name(), COMMAND),
    (w::WINDOW_FLUSH_BEFORE_CLOSE.name(), COMMAND),
];

/// The reads an event renews only when its payload flags that they changed.
const FLAGGED: &[(&str, &str)] = &[
    ("AdeTaskService.ChangeRequests", "refs"),
    ("AdeTaskService.History", "history"),
];

/// The reads of one task an event renews only for the tasks its `taskIds` names; none named means
/// all. Each takes the task id as its only argument.
const SCOPED: &[&str] = &[
    "AdeTaskService.PanelForward",
    "AdeTaskService.Timeline",
    "AdeTaskService.Handovers",
    "AdeTaskService.Artifacts",
    "AdeTaskService.TaskProofs",
];

fn named_tasks(payload: &Json) -> Vec<&str> {
    let ids = payload.get("taskIds").and_then(Json::as_array);
    ids.map_or_else(Vec::new, |ids| {
        ids.iter().filter_map(Json::as_str).collect()
    })
}

/// The prefixes `channel` renews for `payload`; `None` for a channel that renews nothing. A flag
/// the payload lacks reads as changed.
pub fn renews(channel: &str, payload: &Json) -> Option<Vec<Prefix>> {
    let changed = |name: &str| {
        FLAGGED
            .iter()
            .find(|(read, _)| *read == name)
            .is_none_or(|(_, flag)| payload.get(flag).and_then(Json::as_bool) != Some(false))
    };
    ROUTES
        .iter()
        .find(|route| route.channel == channel)
        .map(|route| {
            route
                .renews
                .iter()
                .filter(|name| changed(name))
                .flat_map(|name| {
                    let tasks = named_tasks(payload);
                    if tasks.is_empty() || !SCOPED.contains(name) {
                        return vec![Prefix::named(name)];
                    }
                    let one = |id: &str| Prefix::task(name, id);
                    tasks.into_iter().map(one).collect()
                })
                .collect()
        })
}

/// Marks the keys of `event`'s channel stale. A no-op before the cache is installed.
pub(crate) fn renew(event: &Event, cx: &App) {
    let (Some(client), Some(prefixes)) = (
        cx.try_global::<Client>(),
        renews(&event.channel, &event.payload),
    ) else {
        return;
    };
    for prefix in prefixes {
        match gate::gated(&prefix.name()) {
            Some(name) => gate::signal(name, cx),
            None => client.swr.invalidate(prefix.segments()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::{ROUTES, UNROUTED};

    /// Both halves of `kira-wire`: what `genwire` writes and what is kept by hand.
    fn wire() -> [std::path::PathBuf; 2] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kira-wire/src");
        [source.join("generated"), source.join("core")]
    }

    fn quoted(source: &str, after: &str) -> Vec<String> {
        source
            .split(after)
            .skip(1)
            .filter_map(|rest| rest.split('"').next().map(str::to_owned))
            .collect()
    }

    #[test]
    fn every_channel_is_mapped_or_has_a_reason() {
        let all: BTreeSet<_> = wire()
            .iter()
            .flat_map(|folder| {
                let source = fs::read_to_string(folder.join("channels.rs")).expect("read channels");
                quoted(&source, "Channel::new(\"")
            })
            .collect();
        let mut seen = BTreeSet::new();
        for name in ROUTES
            .iter()
            .map(|route| route.channel)
            .chain(UNROUTED.iter().map(|(name, _)| *name))
        {
            assert!(seen.insert(name), "{name} listed twice");
        }
        let missing: Vec<_> = all
            .iter()
            .filter(|name| !seen.contains(name.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "channels with no route or reason: {missing:?}"
        );
        let unknown: Vec<_> = seen.iter().filter(|name| !all.contains(**name)).collect();
        assert!(unknown.is_empty(), "channels kira-wire lacks: {unknown:?}");
        assert!(UNROUTED.iter().all(|(_, reason)| !reason.is_empty()));
    }

    #[test]
    fn every_route_names_a_real_service_or_method() {
        let mut methods = BTreeSet::new();
        for entry in wire()
            .iter()
            .flat_map(|folder| fs::read_dir(folder).expect("read kira-wire"))
        {
            let source = fs::read_to_string(entry.expect("entry").path()).unwrap_or_default();
            methods.extend(quoted(&source, "Method::new(\""));
        }
        for route in ROUTES {
            assert!(!route.renews.is_empty(), "{} renews nothing", route.channel);
            for name in route.renews {
                let known = methods
                    .iter()
                    .any(|method| method == name || method.starts_with(&format!("{name}.")));
                assert!(
                    known,
                    "{} renews {name}, which no method has",
                    route.channel
                );
            }
        }
    }
}
