import { EXPLAIN_THRESHOLD_ROWS_RANGE } from '@shared/domain/connection';
import {
  agentSettingsSchema,
  appearanceSettingsSchema,
  DEFAULT_AGENT_PROVIDER,
  FONT_SIZE_RANGE,
  HTTP_VERSIONS,
  httpVersionSchema,
  logLevelSchema,
} from '@shared/domain/settings';
import { z } from 'zod';
import { TRACKED_KINDS, type TrackedKind, trackingDefaults } from './trackingConcepts';

// Space's settings, the database module's sections (data, cache, api, dbMcp) included.
export { FONT_SIZE_RANGE, HTTP_VERSIONS };

// Minutes between automatic background fetches; 0 disables it.
export const FETCH_AUTO_INTERVAL_MINUTES_RANGE = { min: 0, max: 1440 } as const;

// Server-owned: two windows disagreeing is a safety issue (force-push confirmation, auto-fetch
// cadence), so edited only in this dialog. Not exported.
const gitSettingsSchema = /*#__PURE__*/ z.object({
  protectedBranches: z.array(z.string()).default(['main', 'master', 'release/*']),
  fetchAutoIntervalMinutes: z
    .number()
    .int()
    .min(FETCH_AUTO_INTERVAL_MINUTES_RANGE.min)
    .max(FETCH_AUTO_INTERVAL_MINUTES_RANGE.max)
    .default(0),
  // git.path: git binary location on this machine. Empty means auto-discover via PATH.
  gitPath: z.string().default(''),
  // 0 = follow appearance.fontSize. Reaches git-ui through --kira-graph-font-size.
  graphFontSize: z.number().int().min(0).max(FONT_SIZE_RANGE.max).default(0),
});

// Bounds a control can violate, exported so schema, input attributes and the validity check share
// one number.
export const CACHE_L2_BUDGET_MB_RANGE = { min: 8, max: 1024 } as const;
export const OP_LOG_RETENTION_DAYS_RANGE = { min: 1, max: 365 } as const;
export const KEPT_RETENTION_MINUTES_RANGE = { min: 5, max: 240 } as const;
export const KEPT_RETENTION_MINUTES_DEFAULT = 60;
// Estimated rows read, never a cost unit: dialects' `cost` fields differ by three orders of
// magnitude.
export const EXPENSIVE_QUERY_ROWS_RANGE = EXPLAIN_THRESHOLD_ROWS_RANGE;

const pageSizeSchema = /*#__PURE__*/ z.union([
  z.literal(10),
  z.literal(100),
  z.literal(1000),
  z.literal(10000),
]);

// Per-section schemas stay unexported: consumers read `Settings`/`SettingsPatch`/`defaultSettings`
// or a pane type.
const dataSettingsSchema = /*#__PURE__*/ z.object({
  defaultPageSize: pageSizeSchema,
});

const cacheSettingsSchema = /*#__PURE__*/ z.object({
  l2BudgetMb: z.number().int().min(CACHE_L2_BUDGET_MB_RANGE.min).max(CACHE_L2_BUDGET_MB_RANGE.max),
});

// The seven request-settings leaves. options.go's normalize() defaults must equal these, field for
// field.

// 0 = no timeout. One hour ceiling: past that a request is a subscription.
export const REQUEST_TIMEOUT_MS_RANGE = { min: 0, max: 3_600_000 } as const;
// 0 = unlimited. Whole MB, like cache.l2BudgetMb.
export const MAX_RESPONSE_MB_RANGE = { min: 0, max: 2048 } as const;
export const MAX_REDIRECTS_RANGE = { min: 0, max: 100 } as const;

const apiSettingsSchema = /*#__PURE__*/ z.object({
  httpVersion: httpVersionSchema.default('2'),
  requestTimeoutMs: z
    .number()
    .int()
    .min(REQUEST_TIMEOUT_MS_RANGE.min)
    .max(REQUEST_TIMEOUT_MS_RANGE.max)
    .default(0),
  maxResponseMb: z
    .number()
    .int()
    .min(MAX_RESPONSE_MB_RANGE.min)
    .max(MAX_RESPONSE_MB_RANGE.max)
    .default(5),
  sslVerify: z.boolean().default(true),
  followRedirects: z.boolean().default(true),
  maxRedirects: z
    .number()
    .int()
    .min(MAX_REDIRECTS_RANGE.min)
    .max(MAX_REDIRECTS_RANGE.max)
    .default(10),
  disableCookieJar: z.boolean().default(true),
});
export type ApiSettings = z.infer<typeof apiSettingsSchema>;

const execActionSchema = /*#__PURE__*/ z.enum(['allow', 'ask', 'deny']);
export type ExecAction = z.infer<typeof execActionSchema>;

// Lenient: Go validates and is authoritative.
const execRuleSchema = /*#__PURE__*/ z.object({
  action: execActionSchema,
  tool: z.string(),
  verbs: z.array(z.string()),
  targets: z.array(z.string()),
  effects: z.array(z.string()),
});
export type ExecRule = z.infer<typeof execRuleSchema>;

const execLevelsSchema = /*#__PURE__*/ z.object({
  read: execActionSchema,
  write: execActionSchema,
  destructive: execActionSchema,
});
export type ExecLevels = z.infer<typeof execLevelsSchema>;

const execReviewSchema = /*#__PURE__*/ z.object({
  read: z.boolean().default(false),
  write: z.boolean().default(false),
  destructive: z.boolean().default(false),
});
export type ExecReview = z.infer<typeof execReviewSchema>;

// Embedded DB MCP server's on/off switch; internal/bridge/dbmcp.go owns the start/stop.
const dbMcpSettingsSchema = /*#__PURE__*/ z.object({
  serverEnabled: z.boolean().default(false),
  // Hold each run_query result for the user's review before the AI client gets it.
  previewResponses: z.boolean().default(false),
  focusOnApproval: z.boolean().default(true),
  // Rules per exec CLI: deny refuses, allow runs, ask always asks.
  execRules: z.array(execRuleSchema).default([]),
  // Action per tool and effect when no rule matches.
  execDefaults: z.record(z.string(), execLevelsSchema).default({}),
  // Per tool and effect: hold output for user review.
  execReview: z.record(z.string(), execReviewSchema).default({}),
  // Read-only: rules or defaults unreadable, so every exec command is refused.
  execRulesInvalid: z.boolean().default(false),
  // Minutes a kept variable lives, fixed when it is stored.
  keptRetentionMinutes: z
    .number()
    .int()
    .min(KEPT_RETENTION_MINUTES_RANGE.min)
    .max(KEPT_RETENTION_MINUTES_RANGE.max)
    .default(KEPT_RETENTION_MINUTES_DEFAULT),
  // List the exec tool (parsed CLI commands) to agents.
  execTool: z.boolean().default(false),
  // A command outside the command grammar: ask raises the card, deny refuses it.
  execUnknown: z.enum(['allow', 'ask', 'deny']).default('allow'),
});

// `advanced` holds only gitLogLevel, the diagnostic log verbosity. Not exported.
const advancedSettingsSchema = /*#__PURE__*/ z.object({
  gitLogLevel: logLevelSchema.default('info'),
  // System notification when a popup waits in a window that is not in front.
  notifyPrompts: z.boolean().default(true),
  opLogRetentionDays: z
    .number()
    .int()
    .min(OP_LOG_RETENTION_DAYS_RANGE.min)
    .max(OP_LOG_RETENTION_DAYS_RANGE.max)
    .default(30),
  // Estimated rows read, never a cost unit: drives the Explain over-threshold flag.
  expensiveQueryRows: z
    .number()
    .int()
    .min(EXPENSIVE_QUERY_ROWS_RANGE.min)
    .max(EXPENSIVE_QUERY_ROWS_RANGE.max)
    .default(100_000),
});

// inlineBlame/dateFormat are this app's own; `.extend` keeps the shared leaves' validation in one
// place.
const appSpaceAppearanceSettingsSchema = /*#__PURE__*/ appearanceSettingsSchema.extend({
  // Inline blame at the end of the cursor line. `.default(true)`: older rows hydrate with it on.
  inlineBlame: z.boolean().default(true),
  // Relative or absolute commit times in the git graph: a per-person preference.
  dateFormat: z.enum(['relative', 'absolute']).default('relative'),
});

// Queue-board UI prefs, persisted so they survive relaunch. Not exported.
const ADE_HISTORY_DAYS_RANGE = { min: 1, max: 365 } as const;
const ADE_WORKDAY_HOURS_RANGE = { min: 1, max: 24 } as const;
const ADE_SPAN_DAY_SHARE_RANGE = { min: 0.05, max: 1 } as const;
// At most 1000 override dates per list: a sanity ceiling.
const ADE_DATE_LIST_MAX = 1000;

const adeIsoDateSchema = /*#__PURE__*/ z
  .string()
  .regex(/^\d{4}-\d{2}-\d{2}$/, 'expected YYYY-MM-DD');
const adeDateListSchema = /*#__PURE__*/ z.array(adeIsoDateSchema).max(ADE_DATE_LIST_MAX);

const adeSettingsSchema = /*#__PURE__*/ z.object({
  historyDays: z
    .number()
    .int()
    .min(ADE_HISTORY_DAYS_RANGE.min)
    .max(ADE_HISTORY_DAYS_RANGE.max)
    .default(14),
  offDays: adeDateListSchema.default([]),
  workWeekendDays: adeDateListSchema.default([]),
  workdayHours: z
    .number()
    .min(ADE_WORKDAY_HOURS_RANGE.min)
    .max(ADE_WORKDAY_HOURS_RANGE.max)
    .default(6),
  spanDayShare: z
    .number()
    .min(ADE_SPAN_DAY_SHARE_RANGE.min)
    .max(ADE_SPAN_DAY_SHARE_RANGE.max)
    .default(0.5),
  headlessSettingSources: z.enum(['user', 'all']).default('all'),
});

// Shared agent.provider leaf plus this app's. Keep-awake holds the Mac awake during agent sessions;
// opt-in. Not exported.
const appAgentSettingsSchema = /*#__PURE__*/ agentSettingsSchema.extend({
  keepAwakeWithAgents: z.boolean().default(false),
  // Desktop notifications. All on by default; notifyEnabled is the master switch.
  notifyEnabled: z.boolean().default(true),
  notifyOnFinished: z.boolean().default(true),
  notifyOnNeedsInput: z.boolean().default(true),
  notifyOnRunEnded: z.boolean().default(true),
  notifyIncludeMessage: z.boolean().default(true),
  // Agent usage limits in the ADE status bar.
  usageEnabled: z.boolean().default(true),
  // Owner rules; Kira adds no gate or approval the owner did not turn on.
  stopGate: z.boolean().default(false),
  confirmTaskCreate: z.boolean().default(false),
  rejectStaleDrafts: z.boolean().default(false),
  reviewDetailsEdits: z.boolean().default(false),
  reviewTaskWrites: z.boolean().default(true),
  stepAgentsSpawn: z.boolean().default(true),
});

// Mobile agents web server. Off until enabled; unprivileged port. Changed via MobileAccessService.
export const MOBILE_PORT_RANGE = { min: 1024, max: 65535 } as const;
const mobileSettingsSchema = /*#__PURE__*/ z.object({
  enabled: z.boolean().default(false),
  port: z.number().int().min(MOBILE_PORT_RANGE.min).max(MOBILE_PORT_RANGE.max).default(7790),
  agentInput: z.boolean().default(false),
});

// The clipboard capture hotkey. The Go side validates the chord (model.ValidCaptureHotkey).
const DEFAULT_CAPTURE_HOTKEY = 'CmdOrCtrl+Shift+K';
const captureSettingsSchema = /*#__PURE__*/ z.object({
  enabled: z.boolean().default(true),
  hotkey: z.string().default(DEFAULT_CAPTURE_HOTKEY),
});

// Per item kind, whether each concept is a meaningful update. Unknown keys drop; missing ones
// default.
function trackingKindSchema(kind: TrackedKind) {
  const entry = TRACKED_KINDS.find((k) => k.kind === kind);
  const shape: Record<string, z.ZodDefault<z.ZodBoolean>> = {};
  for (const c of entry?.concepts ?? []) shape[c.id] = z.boolean().default(c.default);
  return z.object(shape).default(trackingDefaults(kind));
}
const trackingSettingsSchema = /*#__PURE__*/ z.object({
  changeRequest: trackingKindSchema('changeRequest'),
  branch: trackingKindSchema('branch'),
});

// `.default(...)` on every section is load-bearing: older rows lack `advanced`/`git`/`ade`/`agent`
// and must still parse.
const settingsSchema = /*#__PURE__*/ z.object({
  appearance: appSpaceAppearanceSettingsSchema,
  advanced: advancedSettingsSchema.default({
    gitLogLevel: 'info',
    notifyPrompts: true,
    opLogRetentionDays: 30,
    expensiveQueryRows: 100_000,
  }),
  git: gitSettingsSchema.default({
    protectedBranches: ['main', 'master', 'release/*'],
    fetchAutoIntervalMinutes: 0,
    gitPath: '',
    graphFontSize: 0,
  }),
  ade: adeSettingsSchema.default({
    historyDays: 14,
    offDays: [],
    workWeekendDays: [],
    workdayHours: 6,
    spanDayShare: 0.5,
    headlessSettingSources: 'all',
  }),
  agent: appAgentSettingsSchema.default({
    provider: DEFAULT_AGENT_PROVIDER,
    hermetic: false,
    keepAwakeWithAgents: false,
    notifyEnabled: true,
    notifyOnFinished: true,
    notifyOnNeedsInput: true,
    notifyOnRunEnded: true,
    notifyIncludeMessage: true,
    usageEnabled: true,
    stopGate: false,
    confirmTaskCreate: false,
    rejectStaleDrafts: false,
    reviewDetailsEdits: false,
    reviewTaskWrites: true,
    stepAgentsSpawn: true,
  }),
  mobile: mobileSettingsSchema.default({
    enabled: false,
    port: 7790,
    agentInput: false,
  }),
  capture: captureSettingsSchema.default({ enabled: true, hotkey: DEFAULT_CAPTURE_HOTKEY }),
  tracking: trackingSettingsSchema.default({
    changeRequest: trackingDefaults('changeRequest'),
    branch: trackingDefaults('branch'),
  }),
  data: dataSettingsSchema.default({ defaultPageSize: 100 }),
  cache: cacheSettingsSchema.default({ l2BudgetMb: 64 }),
  api: apiSettingsSchema.default({
    httpVersion: '2',
    requestTimeoutMs: 0,
    maxResponseMb: 5,
    sslVerify: true,
    followRedirects: true,
    maxRedirects: 10,
    disableCookieJar: true,
  }),
  dbMcp: dbMcpSettingsSchema.default({
    serverEnabled: false,
    previewResponses: false,
    focusOnApproval: true,
    execRules: [],
    execDefaults: {},
    execReview: {},
    execRulesInvalid: false,
    keptRetentionMinutes: KEPT_RETENTION_MINUTES_DEFAULT,
    execTool: false,
    execUnknown: 'allow',
  }),
});
export type Settings = z.infer<typeof settingsSchema>;

const settingsPatchSchema = /*#__PURE__*/ z.object({
  appearance: appSpaceAppearanceSettingsSchema.partial().optional(),
  advanced: advancedSettingsSchema.partial().optional(),
  git: gitSettingsSchema.partial().optional(),
  ade: adeSettingsSchema.partial().optional(),
  mobile: mobileSettingsSchema.partial().optional(),
  capture: captureSettingsSchema.partial().optional(),
  tracking: trackingSettingsSchema.partial().optional(),
  agent: appAgentSettingsSchema.partial().optional(),
  data: dataSettingsSchema.partial().optional(),
  cache: cacheSettingsSchema.partial().optional(),
  api: apiSettingsSchema.partial().optional(),
  dbMcp: dbMcpSettingsSchema.omit({ execRulesInvalid: true }).partial().optional(),
});
export type SettingsPatch = z.infer<typeof settingsPatchSchema>;

export const defaultSettings: Settings = {
  appearance: {
    fontFamily: 'Menlo, monospace',
    fontSize: 12,
    rowDensity: 'comfortable',
    wordWrap: true,
    rowColoring: true,
    inlineBlame: true,
    dateFormat: 'relative',
  },
  advanced: {
    gitLogLevel: 'info',
    notifyPrompts: true,
    opLogRetentionDays: 30,
    expensiveQueryRows: 100_000,
  },
  git: {
    protectedBranches: ['main', 'master', 'release/*'],
    fetchAutoIntervalMinutes: 0,
    gitPath: '',
    graphFontSize: 0,
  },
  ade: {
    historyDays: 14,
    offDays: [],
    workWeekendDays: [],
    workdayHours: 6,
    spanDayShare: 0.5,
    headlessSettingSources: 'all',
  },
  agent: {
    provider: DEFAULT_AGENT_PROVIDER,
    hermetic: false,
    keepAwakeWithAgents: false,
    notifyEnabled: true,
    notifyOnFinished: true,
    notifyOnNeedsInput: true,
    notifyOnRunEnded: true,
    notifyIncludeMessage: true,
    usageEnabled: true,
    stopGate: false,
    confirmTaskCreate: false,
    rejectStaleDrafts: false,
    reviewDetailsEdits: false,
    reviewTaskWrites: true,
    stepAgentsSpawn: true,
  },
  mobile: {
    enabled: false,
    port: 7790,
    agentInput: false,
  },
  capture: {
    enabled: true,
    hotkey: DEFAULT_CAPTURE_HOTKEY,
  },
  tracking: {
    changeRequest: trackingDefaults('changeRequest'),
    branch: trackingDefaults('branch'),
  },
  data: {
    defaultPageSize: 100,
  },
  cache: {
    l2BudgetMb: 64,
  },
  api: {
    httpVersion: '2',
    requestTimeoutMs: 0,
    maxResponseMb: 5,
    sslVerify: true,
    followRedirects: true,
    maxRedirects: 10,
    disableCookieJar: true,
  },
  dbMcp: {
    serverEnabled: false,
    previewResponses: false,
    focusOnApproval: true,
    execRules: [],
    execDefaults: {},
    execReview: {},
    execRulesInvalid: false,
    keptRetentionMinutes: KEPT_RETENTION_MINUTES_DEFAULT,
    execTool: false,
    execUnknown: 'allow',
  },
};
