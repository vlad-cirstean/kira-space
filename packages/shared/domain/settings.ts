import { z } from 'zod';

// The sections the app's settingsSchema shares with package code: appearance and the logLevel enum.

export const rowDensitySchema = /*#__PURE__*/ z.enum(['compact', 'comfortable']);
export type RowDensity = z.infer<typeof rowDensitySchema>;

export const FONT_SIZE_RANGE = { min: 9, max: 24 } as const;

export const HTTP_VERSIONS = ['1.1', '2'] as const;
export const httpVersionSchema = /*#__PURE__*/ z.enum(HTTP_VERSIONS);
export type HttpVersion = z.infer<typeof httpVersionSchema>;

export const appearanceSettingsSchema = /*#__PURE__*/ z.object({
  fontFamily: z.string(),
  fontSize: z.number(),
  rowDensity: rowDensitySchema,
  // Word wrap in every Monaco surface.
  wordWrap: z.boolean().default(true),
  // `.default(true)`: a stored shape without this key parses as colouring on.
  rowColoring: z.boolean().default(true),
});
export type AppearanceSettings = z.infer<typeof appearanceSettingsSchema>;

// Diagnostic log verbosity, used by `advanced.logLevel` and `advanced.gitLogLevel`.
export const logLevelSchema = /*#__PURE__*/ z.enum(['off', 'error', 'warn', 'info', 'debug']);
export type LogLevel = z.infer<typeof logLevelSchema>;

// The agent harness every new agent run, launch and structured call uses. A string id, not an
// enum: the registered providers live in Go, and an unknown id falls back to the default there.
export const DEFAULT_AGENT_PROVIDER = 'claude';
export const agentSettingsSchema = /*#__PURE__*/ z.object({
  provider: z.string().default(DEFAULT_AGENT_PROVIDER),
  // Agents the app starts skip the user's own agent config.
  hermetic: z.boolean().default(false),
});
export type AgentSettings = z.infer<typeof agentSettingsSchema>;
