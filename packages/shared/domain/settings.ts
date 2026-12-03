import { z } from 'zod';

// The sections the app's settingsSchema shares with package code: appearance and the logLevel
// enum. The app's frontend/src/state/settingsDomain.ts composes settingsSchema/
// settingsPatchSchema/defaultSettings out of this file's exports plus its own sections, the same
// split apps/*/internal/storage/model/settings.go follows against internal/appsettings.

export const rowDensitySchema = /*#__PURE__*/ z.enum(['compact', 'comfortable']);
export type RowDensity = z.infer<typeof rowDensitySchema>;

// P17 D6: the one numeric bound the appearance panes read (input min/max attributes, the
// settings dialog's own validity check), as an exported constant so it's one number, not two
// hard-coded copies.
export const FONT_SIZE_RANGE = { min: 9, max: 24 } as const;

// domain/http.ts's HttpRequestSettingsWire (the Studio HTTP request builder) needs this enum, and
// a shared package may not import apps/*/frontend/src/state/settingsDomain.ts, so it stays here
// rather than moving into settingsDomain.ts with the rest of apiSettingsSchema.
export const HTTP_VERSIONS = ['1.1', '2'] as const;
export const httpVersionSchema = /*#__PURE__*/ z.enum(HTTP_VERSIONS);
export type HttpVersion = z.infer<typeof httpVersionSchema>;

export const appearanceSettingsSchema = /*#__PURE__*/ z.object({
  fontFamily: z.string(),
  // UI-only bound (FONT_SIZE_RANGE) — deliberately not enforced here, same discipline as
  // wordWrap/rowColoring's `.default(...)` below: an already-stored row outside 9-24 must still
  // hydrate.
  fontSize: z.number(),
  rowDensity: rowDensitySchema,
  // P42 D14: word wrap in every Monaco surface (query console, Mongo console, cell editor,
  // definition view, ...). `.default(true)` keeps a settings row saved before this field existed
  // wrapping as it always did.
  wordWrap: z.boolean().default(true),
  // P9: colour grid cell text by the column's data type. `.default(true)` keeps a pre-P9 stored
  // shape parsing to today's behavior (colouring on).
  rowColoring: z.boolean().default(true),
});
export type AppearanceSettings = z.infer<typeof appearanceSettingsSchema>;

// The diagnostic-log-verbosity enum, used by `advanced.logLevel` and `advanced.gitLogLevel`. Go's
// appsettings.ValidLogLevel mirrors this enum.
export const logLevelSchema = /*#__PURE__*/ z.enum(['off', 'error', 'warn', 'info', 'debug']);
export type LogLevel = z.infer<typeof logLevelSchema>;

// P316: the agent harness every new agent run, launch and structured call uses. A string id, not an
// enum: the registered providers live in Go, and an unknown id falls back to the default there.
export const DEFAULT_AGENT_PROVIDER = 'claude';
export const agentSettingsSchema = /*#__PURE__*/ z.object({
  provider: z.string().default(DEFAULT_AGENT_PROVIDER),
  // P455: agents the app starts skip the user's own agent config (P588: off by default).
  hermetic: z.boolean().default(false),
});
export type AgentSettings = z.infer<typeof agentSettingsSchema>;
