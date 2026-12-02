import { z } from 'zod';

// payload of a task.create approval item (internal/ade taskCreatePayload): an orchestrator's request
// for one child task. Approve or deny only; the brief becomes the child's first handover.
export const taskCreatePayloadSchema = /*#__PURE__*/ z.object({
  parentTaskId: z.string(),
  parentTitle: z.string(),
  title: z.string(),
  workflow: z.object({ id: z.string(), name: z.string() }),
  repos: z.array(z.object({ codeRepoId: z.string(), name: z.string(), base: z.string() })),
  brief: z.string(),
});

// payload of a details.edit approval item (internal/ade detailsPayload): the task-folder files of one task
// that wait for the user. Options answer {approved: [paths]}; a path left out is restored.
const detailsEditFileSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  kind: z.string(),
  cause: z.string(),
  text: z.string(),
  collision: z.string().optional(),
});

export const detailsEditPayloadSchema = /*#__PURE__*/ z.object({
  taskId: z.string(),
  taskTitle: z.string(),
  items: z.array(detailsEditFileSchema),
});
