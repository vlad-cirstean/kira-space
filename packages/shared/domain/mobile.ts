import { z } from 'zod';
import { scriptRunStateSchema } from './scriptRuns';

// What a phone reads from /api/runs: a keep-list projection of scriptruns.Run; never a cwd, command
// or output.
export const phoneRunSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  scriptName: z.string(),
  color: z.string(),
  kind: z.enum(['script', 'smart']),
  trigger: z.enum(['terminal', 'manual', 'ade', 'scheduled', 'mcp']),
  state: scriptRunStateSchema,
  createdAt: z.number(),
  startedAt: z.number().nullable(),
  finishedAt: z.number().nullable(),
  taskId: z.string(),
  taskTitle: z.string(),
  branchId: z.string(),
  branchLabel: z.string(),
  resumable: z.boolean(),
  outcome: /*#__PURE__*/ z
    .object({ status: z.string(), reason: z.string(), exitCode: z.number().optional() })
    .nullable(),
});
export type PhoneRun = z.infer<typeof phoneRunSchema>;

export const phoneRunsSchema = /*#__PURE__*/ z.object({ runs: z.array(phoneRunSchema) });

export const phoneComputerSchema = /*#__PURE__*/ z.object({
  docker: /*#__PURE__*/ z
    .object({
      state: z.enum(['ok', 'unavailable']),
      reason: z.string(),
      running: z.number(),
      stopped: z.number(),
      total: z.number(),
    })
    .nullable(),
});
export type PhoneComputer = z.infer<typeof phoneComputerSchema>;

// What a phone reads from /api/ade/plan-settings: the slice of the desktop's ADE settings the Plan
// orders and bands tasks with.
export const phonePlanSettingsSchema = /*#__PURE__*/ z.object({
  historyDays: z.number(),
  offDays: z.array(z.string()),
  workWeekendDays: z.array(z.string()),
  workdayHours: z.number(),
  spanDayShare: z.number(),
});
export type PhonePlanSettings = z.infer<typeof phonePlanSettingsSchema>;
