import type { ApprovalKinds } from '@workbench/approvals/registry';
import { markRaw } from 'vue';
import { taskCreateKind, worktreePrepareKind } from './kindDefs';
import TaskCreateBody from './TaskCreateBody.vue';

// Mirrors the internal/approvals Kind* constants.
export function spaceApprovalKinds(): ApprovalKinds {
  return {
    'task.create': taskCreateKind(markRaw(TaskCreateBody)),
    'worktree.prepare': worktreePrepareKind(),
  };
}
