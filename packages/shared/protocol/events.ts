import type { MaskRule } from '../domain/mask';
import type { VariableScope } from '../domain/variables';

/**
 * Go-to-renderer push channels (`apps/kira-space/internal/bridge/events.go` constants, verbatim);
 * bound-call wire types come from generated bindings.
 */
export const CHANNEL = {
  openSettings: 'kira:menu:openSettings',
  checkForUpdates: 'kira:menu:checkForUpdates',
  newConnection: 'kira:menu:newConnection',
  newRequest: 'kira:menu:newRequest',
  importPostman: 'kira:menu:importPostman',
  importDataGrip: 'kira:menu:importDataGrip',
  toggleProjectPanel: 'kira:menu:toggleProjectPanel',
  toggleOperationsPanel: 'kira:menu:toggleOperationsPanel',
  commandPalette: 'kira:menu:commandPalette',
  tabNext: 'kira:menu:tabNext',
  tabPrev: 'kira:menu:tabPrev',
  tabClose: 'kira:menu:tabClose',
  viewFind: 'kira:menu:viewFind',
  viewRefresh: 'kira:menu:viewRefresh',
  viewRun: 'kira:menu:viewRun',
  viewRunAll: 'kira:menu:viewRunAll',
  viewFormat: 'kira:menu:viewFormat',
  reviewCode: 'kira:menu:reviewCode',
  // Module actions: one chord each; effect follows the active module.
  new: 'kira:menu:new',
  newAlternate: 'kira:menu:newAlternate',
  import: 'kira:menu:import',
  apiEnvironments: 'kira:menu:apiEnvironments',
  appFlushBeforeClose: 'kira:app:flushBeforeClose',
  windowFlushBeforeClose: 'kira:window:flushBeforeClose',
  windowCloseHeld: 'kira:window:closeHeld',
  connectionState: 'kira:connection:state',
  connectionMetadataInvalidated: 'kira:connection:metadataInvalidated',
  connectionsChanged: 'kira:connections:changed',
  settingsChanged: 'kira:settings:changed',
  layoutChanged: 'kira:layout:changed',
  opUpdate: 'kira:op:update',
  opBatch: 'kira:op:batch',
  appMetrics: 'kira:app:metrics',
  schemaChanged: 'kira:schema:changed',
  // Server-streaming call's coalesced message batches, via EmitTo (one window only).
  grpcCall: 'kira:grpc:call',
  gitCredential: 'kira:git:credential',
  // Pairing prompt queue snapshot, paired phones list, server state (Emit to every window).
  mobilePairing: 'kira:mobile:pairing',
  mobileDevices: 'kira:mobile:devices',
  mobileStatus: 'kira:mobile:status',
  // Phone-started launch for one window (EmitTo), and the terminals a phone holds (Emit).
  mobileOpenLaunch: 'kira:mobile:openLaunch',
  mobileTerminals: 'kira:mobile:terminals',
  // Coalesced file groups of a repository-wide search, via EmitTo (one window only).
  codeSearch: 'kira:code:search',
  approvalsChanged: 'kira:approvals:changed',
  // Emit app-wide; payload is a revision.
  keptChanged: 'kira:kept:changed',
  configSyncChanged: 'kira:configSync:changed',
  // One terminal's coalesced output and exit, via EmitTo (one window only).
  terminal: 'kira:terminal:data',
  // Tabs moved to this window (EmitTo, no payload): pull with tabsInbound.
  tabsInbound: 'kira:tabs:inbound',
  windowsChanged: 'kira:windows:changed',
  // Emit, not EmitTo, so every window's tab-strip dropdown stays in sync.
  customScriptsChanged: 'kira:customScripts:changed',
  // One Automations run created or changed (Emit, app-wide); carries the whole run.
  scriptRunsChanged: 'kira:scriptRuns:changed',
  // Log lines a smart run just stored, {runId, chunks} (Emit, app-wide).
  scriptRunLog: 'kira:scriptRunLog:appended',
  // Routed popup list changed (Emit, app-wide); carries every open prompt with its target.
  promptsChanged: 'kira:prompts:changed',
  // A notification click asks one window to show a prompt (EmitTo), {id}.
  promptsReveal: 'kira:prompts:reveal',
  llmPromptsChanged: 'kira:llmPrompts:changed',
  maskRulesChanged: 'kira:maskRules:changed',
  // Connection file or problem set changed, or a secret set or cleared (Emit, payload-free).
  connectionConfigChanged: 'kira:connectionConfig:changed',
  connectionFiltersChanged: 'kira:connection:filtersChanged',
  savedQueriesChanged: 'kira:savedQueries:changed',
  filterHistoryChanged: 'kira:filterHistory:changed',
  // Every live Claude Code session across windows, Emit'd on terminal.Registry.OnChange; app-wide
  // by definition.
  agentSessions: 'kira:agent:sessions',
  // One Claude Code hook firing for one tab, Emit'd: a hook event has no window to address, so each
  // window's store filters by terminalId.
  agentEvent: 'kira:agent:event',
  // Keep-awake toggle state, Emit'd like agentSessions: one machine, so every window's button must
  // agree.
  keepAwake: 'kira:keepAwake:changed',
  // Every Docker host with its state, whole list (Emit, Kira Space only).
  hostsChanged: 'kira:hosts:changed',
  apiDataChanged: 'kira:api:dataChanged',
  // Environment files, their variables and the config panel changed; payload as apiDataChanged.
  environmentsChanged: 'kira:environments:changed',
  // ADE v2 channels (`apps/kira-space/internal/bridge/adewire/channels.go`, verbatim).
  // Payload types live in apps/kira-space/frontend/src/ade/v2/wire.ts.
  adeTaskBoard: 'kira:adetask:board',
  adeTaskWorkflows: 'kira:adetask:workflows',
  // Shared agent context file changed or saved; empty payload, refetch (Kira Space only).
  agentContextChanged: 'kira:agentContext:changed',
  agentSettingsChanged: 'kira:agentSettings:changed',
  // Repo settings file changed or saved, or file errors changed; empty payload (Kira Space only).
  repoConfigChanged: 'kira:repoConfig:changed',
  adeTaskRepos: 'kira:adetask:repos',
  adeTaskLog: 'kira:adetask:log',
  adeTaskSessions: 'kira:adetask:sessions',
  adeTaskOpenSession: 'kira:adetask:openSession',
  adeTaskFilesOpen: 'kira:adetask:filesOpen',
  adeTaskReviewAgent: 'kira:adetask:reviewAgent',
  adeTaskReview: 'kira:adetask:review',
  adeTaskDbAudit: 'kira:adetask:dbAudit',
  proofChanged: 'kira:proof:changed',
} as const;

/**
 * Summed across every process metrics.Sample covers: one app-wide status bar readout, hand-written
 * because it is emitted (`kira:app:metrics`), never returned from a bound call. Mirrors
 * `internal/metrics.Sample` JSON tags. cpuPercent is normalized to whole-machine capacity (0-100),
 * not macOS Activity Monitor's per-core sum; memoryBytes is RSS except on darwin, where it is
 * phys_footprint.
 */
export interface AppMetricsUsage {
  cpuPercent: number;
  memoryBytes: number;
  processCount: number;
}

export interface AppMetricsSample {
  cpuPercent: number;
  memoryBytes: number;
  logicalCPUs: number;
  processCount: number;
  app: AppMetricsUsage;
  agents: AppMetricsUsage;
  scripts: AppMetricsUsage;
}

// Never a bound-call arg or return type, so there is no generated binding to reuse.
export type ApiDataChange =
  | { kind: 'tree' }
  | { kind: 'savedRequest'; itemId: string }
  | { kind: 'variables'; scope: VariableScope; ownerId: string }
  | { kind: 'environments' }
  | { kind: 'config' };

export interface ApiDataChangedEvent {
  changes: ApiDataChange[];
}

/**
 * `kira:terminal:data` payload (internal/bridge/terminal.go's TerminalEvent): one coalesced output
 * chunk or the exit. Hand-written: never a bound-call arg or return, never restored, so no zod
 * schema.
 */
export interface TerminalEvent {
  terminalId: string;
  data?: string; // base64, absent on the exit event
  end: number;
  exited: boolean;
  exitCode?: number;
  error?: string;
}

export interface SavedQueriesChangedEvent {
  connectionId: string;
  kind: string;
}

export interface FilterHistoryChangedEvent {
  connectionId: string;
  path: string;
}

/**
 * `kira:maskRules:changed` payload: one connection's whole rule set per
 * Upsert/Remove/RegenerateKey; `keyRegenerated` is set only by RegenerateKey, when applyRemote must
 * also drop the cached correlation key.
 */
export interface MaskRulesChangedEvent {
  connectionId: string;
  rules: MaskRule[];
  keyRegenerated: boolean;
}
