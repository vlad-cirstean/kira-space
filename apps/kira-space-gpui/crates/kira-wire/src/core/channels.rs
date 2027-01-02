use crate::Channel;
use crate::adewire;
use crate::agentusage;
use crate::approvals;
use crate::bridge;
use crate::configsync;
use crate::docker;
use crate::gitrpc;
use crate::gitsession;
use crate::harness;
use crate::metrics;
use crate::mobileterm;
use crate::model;
use crate::oplog;
use crate::prompts;
use crate::proof;
use crate::scriptruns;
use crate::scripts;
use crate::shell;
use crate::terminal;

pub const ADETASK_BOARD: Channel<adewire::BoardChangedEvent> = Channel::new("kira:adetask:board");

pub const ADETASK_FILES_OPEN: Channel<adewire::FileOpen> = Channel::new("kira:adetask:filesOpen");
pub const ADETASK_LOG: Channel<adewire::LogEvent> = Channel::new("kira:adetask:log");
pub const ADETASK_OPEN_SESSION: Channel<adewire::OpenSessionEvent> =
    Channel::new("kira:adetask:openSession");
pub const ADETASK_REPOS: Channel<()> = Channel::new("kira:adetask:repos");
pub const ADETASK_REVIEW: Channel<adewire::ReviewEvent> = Channel::new("kira:adetask:review");
pub const ADETASK_REVIEW_AGENT: Channel<()> = Channel::new("kira:adetask:reviewAgent");
pub const ADETASK_SESSIONS: Channel<()> = Channel::new("kira:adetask:sessions");
pub const ADETASK_WORKFLOWS: Channel<()> = Channel::new("kira:adetask:workflows");
pub const AGENT_CONTEXT_CHANGED: Channel<()> = Channel::new("kira:agentContext:changed");
pub const AGENT_EVENT: Channel<harness::AgentEvent> = Channel::new("kira:agent:event");
pub const AGENT_REVEAL_SCRIPT_RUN: Channel<bridge::RevealScriptRunEvent> =
    Channel::new("kira:agent:revealScriptRun");
pub const AGENT_REVEAL_TASK: Channel<bridge::RevealTaskEvent> =
    Channel::new("kira:agent:revealTask");
pub const AGENT_REVEAL_TERMINAL: Channel<bridge::RevealTerminalEvent> =
    Channel::new("kira:agent:revealTerminal");
pub const AGENT_SESSIONS: Channel<bridge::AgentSessionsEvent> = Channel::new("kira:agent:sessions");
pub const AGENT_SETTINGS_CHANGED: Channel<()> = Channel::new("kira:agentSettings:changed");
pub const AGENT_USAGE: Channel<agentusage::Snapshot> = Channel::new("kira:agent:usage");

pub const APPROVALS_CHANGED: Channel<Vec<approvals::Item>> = Channel::new("kira:approvals:changed");
pub const APP_FLUSH_BEFORE_CLOSE: Channel<()> = Channel::new("kira:app:flushBeforeClose");
pub const APP_METRICS: Channel<metrics::Sample> = Channel::new("kira:app:metrics");
pub const CAPTURE_ITEM: Channel<bridge::CaptureItem> = Channel::new("kira:capture:item");
pub const CAPTURE_STATUS: Channel<shell::HotkeyState> = Channel::new("kira:capture:status");
pub const CODE_SEARCH: Channel<bridge::CodeSearchEvent> = Channel::new("kira:code:search");
pub const CONFIG_SYNC_CHANGED: Channel<configsync::Status> =
    Channel::new("kira:configSync:changed");

pub const CUSTOM_SCRIPTS_CHANGED: Channel<scripts::Snapshot> =
    Channel::new("kira:customScripts:changed");
pub const DOCKER_CHANGED: Channel<docker::ChangedEvent> = Channel::new("kira:docker:changed");
pub const DOCKER_EXEC: Channel<terminal::Event> = Channel::new("kira:docker:exec");
pub const DOCKER_LOGS: Channel<docker::LogsEvent> = Channel::new("kira:docker:logs");
pub const DOCKER_RESTORE: Channel<docker::RestoreState> = Channel::new("kira:docker:restore");
pub const DOCKER_STATS: Channel<docker::StatsEvent> = Channel::new("kira:docker:stats");
pub const DOCKER_STATUS: Channel<docker::Status> = Channel::new("kira:docker:status");
pub const ENGINE_STATE: Channel<()> = Channel::new("kira:engine:state");

pub const GIT_AUTO_FETCH_CHANGED: Channel<gitsession::AutoFetchEvent> =
    Channel::new("kira:git:autoFetch.changed");
pub const GIT_CREDENTIAL: Channel<Vec<bridge::GitCredentialPrompt>> =
    Channel::new("kira:git:credential");
pub const GIT_REMOTE_PROGRESS: Channel<gitsession::RemoteProgress> =
    Channel::new("kira:git:remote.progress");
pub const GIT_REPO_CHANGED: Channel<gitsession::Event> = Channel::new("kira:git:repo.changed");
pub const GIT_REPO_SETTINGS_CHANGED: Channel<gitrpc::RepoSettingsChangedPayload> =
    Channel::new("kira:git:repoSettings.changed");

pub const HOSTS_CHANGED: Channel<Vec<bridge::HostView>> = Channel::new("kira:hosts:changed");
pub const KEEP_AWAKE_CHANGED: Channel<bridge::KeepAwakeStatus> =
    Channel::new("kira:keepAwake:changed");

pub const LAYOUT_CHANGED: Channel<model::Layout> = Channel::new("kira:layout:changed");
pub const LLM_PROMPTS_CHANGED: Channel<bridge::LlmPromptsChangedEvent> =
    Channel::new("kira:llmPrompts:changed");

pub const MENU_API_ENVIRONMENTS: Channel<()> = Channel::new("kira:menu:apiEnvironments");
pub const MENU_CHECK_FOR_UPDATES: Channel<()> = Channel::new("kira:menu:checkForUpdates");
pub const MENU_COMMAND_PALETTE: Channel<()> = Channel::new("kira:menu:commandPalette");
pub const MENU_IMPORT: Channel<()> = Channel::new("kira:menu:import");
pub const MENU_IMPORT_DATA_GRIP: Channel<()> = Channel::new("kira:menu:importDataGrip");
pub const MENU_IMPORT_POSTMAN: Channel<()> = Channel::new("kira:menu:importPostman");
pub const MENU_NEW: Channel<()> = Channel::new("kira:menu:new");
pub const MENU_NEW_ALTERNATE: Channel<()> = Channel::new("kira:menu:newAlternate");
pub const MENU_NEW_CONNECTION: Channel<()> = Channel::new("kira:menu:newConnection");
pub const MENU_NEW_REQUEST: Channel<()> = Channel::new("kira:menu:newRequest");
pub const MENU_OPEN_SETTINGS: Channel<()> = Channel::new("kira:menu:openSettings");
pub const MENU_REVIEW_CODE: Channel<()> = Channel::new("kira:menu:reviewCode");
pub const MENU_TAB_CLOSE: Channel<()> = Channel::new("kira:menu:tabClose");
pub const MENU_TAB_NEXT: Channel<()> = Channel::new("kira:menu:tabNext");
pub const MENU_TAB_PREV: Channel<()> = Channel::new("kira:menu:tabPrev");
pub const MENU_TOGGLE_OPERATIONS_PANEL: Channel<()> =
    Channel::new("kira:menu:toggleOperationsPanel");
pub const MENU_TOGGLE_PROJECT_PANEL: Channel<()> = Channel::new("kira:menu:toggleProjectPanel");
pub const MENU_VIEW_FIND: Channel<()> = Channel::new("kira:menu:viewFind");
pub const MENU_VIEW_FORMAT: Channel<()> = Channel::new("kira:menu:viewFormat");
pub const MENU_VIEW_REFRESH: Channel<()> = Channel::new("kira:menu:viewRefresh");
pub const MENU_VIEW_RUN: Channel<()> = Channel::new("kira:menu:viewRun");
pub const MENU_VIEW_RUN_ALL: Channel<()> = Channel::new("kira:menu:viewRunAll");
pub const MOBILE_DEVICES: Channel<Vec<model::MobileDevice>> = Channel::new("kira:mobile:devices");
pub const MOBILE_OPEN_LAUNCH: Channel<bridge::WindowOpenLaunchEvent> =
    Channel::new("kira:mobile:openLaunch");
pub const MOBILE_PAIRING: Channel<bridge::MobilePairingSnapshot> =
    Channel::new("kira:mobile:pairing");
pub const MOBILE_STATUS: Channel<bridge::MobileStatus> = Channel::new("kira:mobile:status");
pub const MOBILE_TERMINALS: Channel<Vec<mobileterm::Hold>> = Channel::new("kira:mobile:terminals");
pub const OPENED_FILES_ARRIVED: Channel<()> = Channel::new("kira:openedFiles:arrived");
pub const OP_BATCH: Channel<Vec<oplog::Record>> = Channel::new("kira:op:batch");
pub const OP_UPDATE: Channel<oplog::Record> = Channel::new("kira:op:update");
pub const PROMPTS_CHANGED: Channel<Vec<prompts::Routed>> = Channel::new("kira:prompts:changed");
pub const PROMPTS_REVEAL: Channel<bridge::PromptRevealEvent> = Channel::new("kira:prompts:reveal");
pub const PROOF_CHANGED: Channel<proof::Changed> = Channel::new("kira:proof:changed");
pub const REPO_CONFIG_CHANGED: Channel<()> = Channel::new("kira:repoConfig:changed");

pub const SCRIPT_RUNS_CHANGED: Channel<scriptruns::Run> = Channel::new("kira:scriptRuns:changed");
pub const SCRIPT_RUN_LOG_APPENDED: Channel<scriptruns::LogPush> =
    Channel::new("kira:scriptRunLog:appended");
pub const SETTINGS_CHANGED: Channel<model::Settings> = Channel::new("kira:settings:changed");
pub const TABS_INBOUND: Channel<()> = Channel::new("kira:tabs:inbound");
pub const TERMINAL_DATA: Channel<terminal::Event> = Channel::new("kira:terminal:data");
pub const WINDOWS_CHANGED: Channel<()> = Channel::new("kira:windows:changed");
pub const WINDOW_CLOSE_HELD: Channel<()> = Channel::new("kira:window:closeHeld");
pub const WINDOW_FLUSH_BEFORE_CLOSE: Channel<()> = Channel::new("kira:window:flushBeforeClose");
