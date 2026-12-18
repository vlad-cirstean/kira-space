import { z } from 'zod';

// payload of a task.create approval item (internal/ade taskCreatePayload): an orchestrator's
// request for one child task; approve or deny only.
export const taskCreatePayloadSchema = /*#__PURE__*/ z.object({
  parentTaskId: z.string(),
  parentTitle: z.string(),
  title: z.string(),
  workflow: z.string().optional(),
  repos: z.array(z.object({ codeRepoId: z.string(), name: z.string(), base: z.string() })),
  brief: z.string(),
});
