import { z } from 'zod';
import { paletteColorSchema } from './color';
import { secretStorageStatusSchema } from './secrets';

// Zod schemas mirroring internal/scripts; the Fields/full split follows mask.ts.

const scriptDirModeSchema = /*#__PURE__*/ z.enum(['kira', 'fixed']);

const scriptKindSchema = /*#__PURE__*/ z.enum(['script', 'smart']);

const scriptParamTypeSchema = /*#__PURE__*/ z.enum(['text', 'select', 'multiselect']);

// Mirrors scripts.Param.
const scriptParamSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  type: scriptParamTypeSchema,
  options: z.array(z.string()),
  default: z.array(z.string()),
  required: z.boolean(),
  secret: z.boolean(),
});

// Mirrors scripts.MCPChoice.
const mcpChoiceSchema = /*#__PURE__*/ z.object({
  server: z.string(),
  allTools: z.boolean(),
  tools: z.array(z.string()),
});

// Mirrors scripts.Smart.
const smartSettingsSchema = /*#__PURE__*/ z.object({
  model: z.string(),
  maxBudgetUsd: z.number(),
  // No cost cap: maxBudgetUsd is 0; needed on a provider that cannot cap cost.
  noCostCap: z.boolean(),
  timeout: z.string(),
  tools: z.array(z.string()),
  bashPatterns: z.array(z.string()),
  mcp: z.array(mcpChoiceSchema),
});

// Mirrors scripts.Schedule: makes a script recurring.
const scriptScheduleSchema = /*#__PURE__*/ z.object({
  cron: z.string(),
  timezone: z.string(),
  enabled: z.boolean(),
  // Ask before each run.
  confirm: z.boolean(),
  timeout: z.string(),
  // Fixed non-secret param values.
  params: z.record(z.string(), z.array(z.string())),
  taskId: z.string(),
  branchId: z.string(),
});

const mcpAccessSchema = /*#__PURE__*/ z.object({
  enabled: z.boolean(),
  description: z.string(),
  // 'prompt' asks before each agent run.
  run: /*#__PURE__*/ z.enum(['prompt', 'allow']),
  mode: /*#__PURE__*/ z.enum(['short', 'long']),
  timeout: z.string(),
});
// Mirrors scripts.CustomScript: one run's config plus state. The file is the authority; the Go
// validator checks it.
export const customScriptSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  name: z.string(),
  command: z.string(),
  kind: scriptKindSchema,
  params: z.array(scriptParamSchema),
  // null for a normal script.
  smart: smartSettingsSchema.nullable(),
  schedule: scriptScheduleSchema.nullable(),
  mcp: mcpAccessSchema.nullable().default(null),
  dirMode: scriptDirModeSchema,
  workingDir: z.string(),
  color: paletteColorSchema,
  // The panel group; '' is ungrouped.
  collection: z.string(),
  useAdeDir: z.boolean(),
  // Binding to the global environments: 'off', 'active' or an environment id; absent reads as off.
  environment: z.string().optional(),
  sortOrder: z.number(),
  createdAt: z.string(),
  updatedAt: z.string(),
  // Secret params that have a saved value; never the value itself.
  savedSecrets: z.array(z.string()),
});
export type CustomScript = z.infer<typeof customScriptSchema>;

const scriptCollectionSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  sortOrder: z.number(),
});

const scriptFileProblemSchema = /*#__PURE__*/ z.object({
  file: z.string(),
  id: z.string(),
  line: z.number(),
  message: z.string(),
  // A previous valid version keeps running.
  lastGood: z.boolean(),
});

export const scriptsSnapshotSchema = /*#__PURE__*/ z.object({
  // The runs folder.
  dir: z.string(),
  collections: z.array(scriptCollectionSchema),
  scripts: z.array(customScriptSchema),
  problems: z.array(scriptFileProblemSchema),
  // Fixed for the process; off means a secret param's value cannot be saved.
  secretStorage: secretStorageStatusSchema,
});

export const scriptFileViewSchema = /*#__PURE__*/ z.object({
  file: z.string(),
  id: z.string(),
  path: z.string(),
  text: z.string(),
  hash: z.string(),
  problem: z.object({ line: z.number(), message: z.string() }).nullable(),
  lastGood: z.boolean(),
  editable: z.boolean(),
});

// Mirrors scripts.File: the decoded run file in its own keys (snake_case, omitted when empty). The
// form edits this shape.
const runFileStringsSchema = /*#__PURE__*/ z.union([z.string(), z.array(z.string())]);
const runFileSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  kind: z.string().optional(),
  command: z.string().optional(),
  prompt: z.string().optional(),
  collection: z.string().optional(),
  color: z.string().optional(),
  dir: z.string().optional(),
  path: z.string().optional(),
  use_ade_dir: z.boolean().optional(),
  environment: z.string().optional(),
  params: z
    .array(
      z.object({
        name: z.string(),
        type: z.string(),
        options: z.array(z.string()).optional(),
        default: runFileStringsSchema.optional(),
        required: z.boolean().optional(),
        secret: z.boolean().optional(),
      }),
    )
    .optional(),
  smart: z
    .object({
      model: z.string().optional(),
      max_budget_usd: z.number().optional(),
      no_cost_cap: z.boolean().optional(),
      timeout: z.string().optional(),
      tools: z.array(z.string()).optional(),
      bash_patterns: z.array(z.string()).optional(),
      mcp: z
        .array(
          z.object({
            server: z.string(),
            all_tools: z.boolean().optional(),
            tools: z.array(z.string()).optional(),
          }),
        )
        .optional(),
    })
    .optional(),
  schedule: z
    .object({
      cron: z.string(),
      timezone: z.string().optional(),
      enabled: z.boolean(),
      confirm: z.boolean(),
      timeout: z.string().optional(),
      params: z.record(z.string(), runFileStringsSchema).optional(),
    })
    .optional(),
  mcp: z
    .object({
      enabled: z.boolean().optional(),
      description: z.string().optional(),
      run: z.enum(['prompt', 'allow']).optional(),
      mode: z.enum(['short', 'long']).optional(),
      timeout: z.string().optional(),
    })
    .optional(),
});

// Mirrors configfs.FormResult: the draft after edits and its decoded value, or the problem with its
// line.
export const runFormResultSchema = /*#__PURE__*/ z.object({
  text: z.string(),
  value: runFileSchema.nullable(),
  problem: z
    .object({
      line: z.number(),
      col: z.number().optional(),
      path: z.string().optional(),
      message: z.string(),
    })
    .nullable(),
});

export const scriptDirSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  mode: /*#__PURE__*/ z.enum(['kira', 'fixed', 'worktree']),
  base: z.string(),
  blocker: z.string(),
  // 'repo · branch' of a worktree folder; pending = created on Run.
  branch: z.string(),
  pending: z.boolean(),
});

// Mirrors harness.UserServer: a server `claude mcp list` reports, never its args, env or headers.
const scriptMcpServerSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  transport: z.string(),
  target: z.string(),
  // '' for a server from Kira's agent settings: never health-checked.
  status: z.enum(['', 'connected', 'failed', 'needsAuth', 'pending', 'unknown']),
});

// The picker's list and source: Kira's agent settings (app) when hermetic, else the agent CLI's own
// list (agent).
export const scriptMcpServerListSchema = /*#__PURE__*/ z.object({
  source: z.enum(['app', 'agent']),
  servers: z.array(scriptMcpServerSchema),
});
