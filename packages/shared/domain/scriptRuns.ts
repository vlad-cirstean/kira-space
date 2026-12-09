import { z } from 'zod';
import { paletteColorSchema } from './color';
import { runOutcomeSchema } from './runOutcome';
import { scriptDirSchema } from './scripts';

// Mirrors scriptruns.Run — one Automations execution.
export const scriptRunStateSchema = /*#__PURE__*/ z.enum([
  'running',
  'done',
  'failed',
  'cancelled',
  'blocked',
  'waiting',
  'skipped',
]);
export type ScriptRunState = z.infer<typeof scriptRunStateSchema>;

export const scriptRunParamSchema = /*#__PURE__*/ z.object({ name: z.string(), value: z.string() });
export type ScriptRunParam = z.infer<typeof scriptRunParamSchema>;

export const scriptRunToolsSchema = /*#__PURE__*/ z.object({
  tools: z.array(z.string()),
  allowedTools: z.array(z.string()),
  mcpServers: z.array(z.string()),
});
export type ScriptRunTools = z.infer<typeof scriptRunToolsSchema>;

export const scriptRunSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  scriptId: z.string(),
  scriptName: z.string(),
  color: paletteColorSchema,
  kind: z.enum(['script', 'smart']),
  trigger: z.enum(['terminal', 'manual', 'ade', 'scheduled', 'mcp']),
  state: scriptRunStateSchema,
  terminalId: z.string(),
  cwd: z.string(),
  command: z.string(),
  outcome: runOutcomeSchema.nullable(),
  createdAt: z.number(),
  startedAt: z.number().nullable(),
  finishedAt: z.number().nullable(),
  model: z.string(),
  sessionId: z.string(),
  prompt: z.string(),
  params: z.array(scriptRunParamSchema),
  tools: scriptRunToolsSchema,
  taskId: z.string(),
  taskTitle: z.string(),
  branchId: z.string(),
  branchLabel: z.string(),
  provider: z.string(),
  resumedFrom: z.string(),
  resumable: z.boolean(),
});
export type ScriptRun = z.infer<typeof scriptRunSchema>;

export const scriptRunLogChunkSchema = /*#__PURE__*/ z.object({
  seq: z.number(),
  stream: z.enum(['stdout', 'stderr', 'event']),
  text: z.string(),
});
export type ScriptRunLogChunk = z.infer<typeof scriptRunLogChunkSchema>;

export const scriptRunLogPageSchema = /*#__PURE__*/ z.object({
  chunks: z.array(scriptRunLogChunkSchema),
  truncated: z.boolean(),
});
export type ScriptRunLogPage = z.infer<typeof scriptRunLogPageSchema>;

export const scriptRunLogPushSchema = /*#__PURE__*/ z.object({
  runId: z.string(),
  chunks: z.array(scriptRunLogChunkSchema),
});
export type ScriptRunLogPush = z.infer<typeof scriptRunLogPushSchema>;

export const scriptRunEnvVarSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  secret: z.boolean(),
  // The param a row comes from, or `env:<environment name>` for a bound-environment variable.
  fromVar: z.string(),
  saved: z.boolean(),
});
export type ScriptRunEnvVar = z.infer<typeof scriptRunEnvVarSchema>;

export const scriptRunPartSchema = /*#__PURE__*/ z.object({
  text: z.string(),
  var: z.string(),
  value: z.string(),
});
export type ScriptRunPart = z.infer<typeof scriptRunPartSchema>;

export const scriptRunTaskChoiceSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  title: z.string(),
});
export type ScriptRunTaskChoice = z.infer<typeof scriptRunTaskChoiceSchema>;

export const scriptRunBranchChoiceSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  label: z.string(),
  disabled: z.boolean(),
  why: z.string(),
});
export type ScriptRunBranchChoice = z.infer<typeof scriptRunBranchChoiceSchema>;

export const scriptRunAdeSchema = /*#__PURE__*/ z.object({
  taskId: z.string(),
  taskTitle: z.string(),
  branchId: z.string(),
  branchLabel: z.string(),
});
export type ScriptRunAde = z.infer<typeof scriptRunAdeSchema>;

export const scriptRunPreviewSchema = /*#__PURE__*/ z.object({
  kind: z.enum(['script', 'smart']),
  missing: z.array(z.string()),
  blocker: z.string(),
  // Why a saved secret value could not be read; '' when none.
  secretIssue: z.string(),
  dir: scriptDirSchema,
  body: z.string(),
  prompt: z.array(scriptRunPartSchema),
  suffix: z.string(),
  env: z.array(scriptRunEnvVarSchema),
  // Environment variables the run does not get: invalid name, KIRA_ prefix, secret of a smart run.
  envSkipped: z.array(z.string()).optional(),
  // The bound environment holds a secret.
  envSecret: z.boolean().optional(),
  command: z.string(),
  model: z.string(),
  maxBudgetUsd: z.number(),
  timeout: z.string(),
  tools: z.array(z.string()),
  allowedTools: z.array(z.string()),
  mcpServers: z.array(z.string()),
  hash: z.string(),
  needs: z.object({
    tasks: z.array(scriptRunTaskChoiceSchema),
    branches: z.array(scriptRunBranchChoiceSchema),
  }),
  ade: scriptRunAdeSchema.nullable(),
});
export type ScriptRunPreview = z.infer<typeof scriptRunPreviewSchema>;

export interface ScriptRunArgs {
  scriptId: string;
  params: Record<string, string[]>;
  prompt: string | null;
  taskId: string;
  branchId: string;
  listTasks?: boolean;
}

export const scriptRunStartedSchema = /*#__PURE__*/ z.object({
  runId: z.string(),
  terminal: z.object({ token: z.string(), cwd: z.string() }).nullable(),
});
export type ScriptRunStarted = z.infer<typeof scriptRunStartedSchema>;

// Mirrors scriptruns.ResumeLaunch: the command continuing a run's conversation, and its single-use
// env token.
export const scriptRunResumeLaunchSchema = /*#__PURE__*/ z.object({
  command: z.string(),
  token: z.string(),
});
export type ScriptRunResumeLaunch = z.infer<typeof scriptRunResumeLaunchSchema>;

export const scriptRunRestoreStatusSchema = /*#__PURE__*/ z.enum([
  'ready',
  'running',
  'needsInput',
  'gone',
  'blocked',
]);
export type ScriptRunRestoreStatus = z.infer<typeof scriptRunRestoreStatusSchema>;

export const scriptRunRestoreItemSchema = /*#__PURE__*/ z.object({
  runId: z.string(),
  scriptId: z.string(),
  scriptName: z.string(),
  color: paletteColorSchema,
  kind: z.enum(['script', 'smart']),
  trigger: z.enum(['terminal', 'manual', 'ade', 'scheduled', 'mcp']),
  taskId: z.string(),
  taskTitle: z.string(),
  branchId: z.string(),
  branchLabel: z.string(),
  // What the new run would use, not what the old one did.
  cwd: z.string(),
  command: z.string(),
  model: z.string(),
  // A smart run continues its saved conversation.
  resume: z.boolean(),
  params: z.array(scriptRunParamSchema),
  endedAt: z.number(),
  hash: z.string(),
  status: scriptRunRestoreStatusSchema,
  reason: z.string(),
});
export type ScriptRunRestoreItem = z.infer<typeof scriptRunRestoreItemSchema>;

export const scriptRunRestoreStateSchema = /*#__PURE__*/ z.object({
  items: z.array(scriptRunRestoreItemSchema),
});
export type ScriptRunRestoreState = z.infer<typeof scriptRunRestoreStateSchema>;

export interface ScriptRunRestoreChoice {
  runId: string;
  hash: string;
}

export const scriptRunRestoreResultSchema = /*#__PURE__*/ z.object({
  items: z.array(
    z.object({
      runId: z.string(),
      started: scriptRunStartedSchema.nullable(),
      code: z.string(),
      error: z.string(),
    }),
  ),
});
export type ScriptRunRestoreResult = z.infer<typeof scriptRunRestoreResultSchema>;
