import type { MaskRule } from '../domain/mask';
import type { VariableScope } from '../domain/variables';

/** The Go→renderer push channels (`apps/kira-space/internal/bridge/events.go`'s constants, verbatim).
 *  Wire types for bound calls come from the generated bindings. */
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
  // Space only: the Review Code menu item (ade.reviewCode).
  reviewCode: 'kira:menu:reviewCode',
  // Module actions: one chord each, effect follows the active module.
  new: 'kira:menu:new',
  newAlternate: 'kira:menu:newAlternate',
  import: 'kira:menu:import',
  apiEnvironments: 'kira:menu:apiEnvironments',
  appFlushBeforeClose: 'kira:app:flushBeforeClose',
  windowFlushBeforeClose: 'kira:window:flushBeforeClose',
  connectionState: 'kira:connection:state',
  connectionMetadataInvalidated: 'kira:connection:metadataInvalidated',
  connectionsChanged: 'kira:connections:changed',
  settingsChanged: 'kira:settings:changed',
  layoutChanged: 'kira:layout:changed',
  opUpdate: 'kira:op:update',
  opBatch: 'kira:op:batch',
  appMetrics: 'kira:app:metrics',
  schemaChanged: 'kira:schema:changed',
  // A server-streaming call's coalesced message batches, delivered via EmitTo (one window
  // only) — the one genuinely new push channel this phase adds.
  grpcCall: 'kira:grpc:call',
  // Every pending credential prompt raised by the git stream or the ADE board.
  gitCredential: 'kira:git:credential',
  // The phone pairing prompt's queue snapshot, the paired phones list and the server state
  // (Emit to every window).
  mobilePairing: 'kira:mobile:pairing',
  mobileDevices: 'kira:mobile:devices',
  mobileStatus: 'kira:mobile:status',
  // A phone-started launch for one window to open (EmitTo), and the terminals a phone
  // currently holds (Emit).
  mobileOpenLaunch: 'kira:mobile:openLaunch',
  mobileTerminals: 'kira:mobile:terminals',
  // A repository-wide search's coalesced file groups, delivered via EmitTo (one window
  // only) — grpcCall's own shape, restated for a payload that shares no field with it.
  codeSearch: 'kira:code:search',
  // The pending agent approvals list (internal/approvals), Emit app-wide.
  approvalsChanged: 'kira:approvals:changed',
  // The kept variable set changed (internal/keptvars), Emit app-wide; payload is a revision.
  keptChanged: 'kira:kept:changed',
  // The shared-config sync Status (internal/configsync), Emit app-wide.
  configSyncChanged: 'kira:configSync:changed',
  // One terminal's coalesced output and its exit, delivered via EmitTo (one window
  // only) — codeSearch's own shape, restated for a byte payload.
  terminal: 'kira:terminal:data',
  // Tabs were moved to this window (EmitTo, no payload): pull them with tabsInbound.
  tabsInbound: 'kira:tabs:inbound',
  // A window opened or closed (Emit, app-wide, no payload).
  windowsChanged: 'kira:windows:changed',
  // The custom-scripts list changed — connectionsChanged's own shape (Emit, not EmitTo,
  // so every window's tab-strip dropdown stays in sync).
  customScriptsChanged: 'kira:customScripts:changed',
  // One Automations run was created or changed (Emit, app-wide) — carries the whole run.
  scriptRunsChanged: 'kira:scriptRuns:changed',
  // Log lines a smart run just stored, {runId, chunks} (Emit, app-wide).
  scriptRunLog: 'kira:scriptRunLog:appended',
  // The routed popup list changed (Emit, app-wide) — carries every open prompt with its target.
  promptsChanged: 'kira:prompts:changed',
  // A notification click asks one window to show a prompt (EmitTo), {id}.
  promptsReveal: 'kira:prompts:reveal',
  // The LLM prompt overrides file changed (Emit, app-wide), {revision}.
  llmPromptsChanged: 'kira:llmPrompts:changed',
  maskRulesChanged: 'kira:maskRules:changed',
  // A connection file or the problem set changed, or a secret was set or cleared (Emit, payload-free).
  connectionConfigChanged: 'kira:connectionConfig:changed',
  // A file changed one connection's left panel visibility (Emit), {connectionId, visibility}.
  connectionFiltersChanged: 'kira:connection:filtersChanged',
  // A saved query was written (Save/Update/Delete/Touch), Emit'd app-wide, {connectionId, kind}.
  savedQueriesChanged: 'kira:savedQueries:changed',
  // One filter-history row was recorded (Emit, app-wide), {connectionId, path}.
  filterHistoryChanged: 'kira:filterHistory:changed',
  // Every live Claude Code session across every window, Emit'd (not EmitTo) whenever
  // terminal.Registry.OnChange fires — customScriptsChanged's own shape, app-wide by definition.
  agentSessions: 'kira:agent:sessions',
  // One Claude Code hook firing for one tab, Emit'd (not EmitTo) — a hook event has no
  // window to address, so every window's own store filters by terminalId against tabs it owns.
  agentEvent: 'kira:agent:event',
  // The titlebar keep-awake toggle's own state, Emit'd (not EmitTo) exactly like
  // agentSessions — one machine, one assertion, so every window's button must agree.
  keepAwake: 'kira:keepAwake:changed',
  apiDataChanged: 'kira:api:dataChanged',
  // ADE v2 channels (`apps/kira-space/internal/bridge/adewire/channels.go`, verbatim).
  // Payload types live in apps/kira-space/frontend/src/ade/v2/wire.ts.
  adeTaskBoard: 'kira:adetask:board',
  adeTaskWorkflows: 'kira:adetask:workflows',
  // The shared agent context file changed or was saved; empty payload, refetch (Kira Space only).
  agentContextChanged: 'kira:agentContext:changed',
  agentSettingsChanged: 'kira:agentSettings:changed',
  // A repo settings file changed or was saved, or the set of file errors changed; empty payload (Kira Space only).
  repoConfigChanged: 'kira:repoConfig:changed',
  adeTaskRepos: 'kira:adetask:repos',
  adeTaskRuns: 'kira:adetask:runs',
  adeTaskLog: 'kira:adetask:log',
  adeTaskSessions: 'kira:adetask:sessions',
  adeTaskOpenSession: 'kira:adetask:openSession',
  adeTaskReview: 'kira:adetask:review',
  adeTaskUpdates: 'kira:adetask:updates',
  // The Studio audit trail of one task changed, {taskId}.
  adeTaskDbAudit: 'kira:adetask:dbAudit',
  // Validation-proof sessions changed (Emit, app-wide), {sessionId}.
  proofChanged: 'kira:proof:changed',
} as const;

/** Summed across every process metrics.Sample covers: one app-wide readout for the status bar, hand-written because it is emitted (`kira:app:metrics`), never returned from a bound call.
 *  Mirrors `apps/kira-space/internal/metrics.Sample`'s JSON tags. cpuPercent is normalized to the machine's whole capacity (0-100), not macOS Activity Monitor's per-core sum (StatusBar.vue's tooltip says so);
 *  memoryBytes is RSS everywhere except darwin, where it is phys_footprint (Activity Monitor's "Memory" column). logicalCPUs and processCount let the tooltip say what they are percentages and totals of;
 *  the top-level figures sum app + agents + scripts (agent CLI and script process trees Kira launched, subprocesses included). */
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

// Never a bound-call arg or return type, so — AppMetricsSample's own comment applies verbatim —
// there is no generated binding to reuse.
export type ApiDataChange =
  | { kind: 'tree' }
  | { kind: 'savedRequest'; itemId: string }
  | { kind: 'variables'; scope: VariableScope; ownerId: string }
  | { kind: 'environments' }
  | { kind: 'config' };

export interface ApiDataChangedEvent {
  changes: ApiDataChange[];
}

/** `kira:terminal:data` payload (internal/bridge/terminal.go's TerminalEvent): one coalesced chunk of a session's output, or its exit.
 *  Hand-written: never a bound-call arg or return, and never restored, so no zod schema has anything to guard. */
export interface TerminalEvent {
  terminalId: string;
  data?: string; // base64, absent on the exit event
  /** Cumulative bytes of the session's output including this chunk. */
  end: number;
  exited: boolean;
  exitCode?: number;
  error?: string;
}

/** `kira:savedQueries:changed`'s payload (internal/bridge/queries.go's SavedQueriesChangedEvent). */
export interface SavedQueriesChangedEvent {
  connectionId: string;
  kind: string;
}

/** `kira:filterHistory:changed`'s payload (internal/bridge/queries.go's FilterHistoryChangedEvent). */
export interface FilterHistoryChangedEvent {
  connectionId: string;
  path: string;
}

/** `kira:maskRules:changed` payload (internal/bridge/maskrules.go's MaskRulesChangedEvent): one connection's rule set, sent whole on every Upsert/Remove/RegenerateKey;
 *  `keyRegenerated` is set only by RegenerateKey, when state/maskRules.ts's applyRemote must also drop the cached correlation key. */
export interface MaskRulesChangedEvent {
  connectionId: string;
  rules: MaskRule[];
  keyRegenerated: boolean;
}
