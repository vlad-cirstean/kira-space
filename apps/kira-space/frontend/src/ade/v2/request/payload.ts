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

// payload of a worktree.prepare approval item (internal/ade worktreePreparePayload): the prepare
// script of someone else's branch an agent wants to run; approve or deny only.
export const worktreePreparePayloadSchema = /*#__PURE__*/ z.object({
  taskTitle: z.string(),
  owner: z.string(),
  repos: z.array(z.object({ repo: z.string(), branch: z.string(), script: z.string() })),
});
