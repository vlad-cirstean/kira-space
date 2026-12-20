import { taskCreateKind, worktreePrepareKind } from '@ade/request/kindDefs';
import type { ApprovalKinds } from '@workbench/approvals/registry';
import { markRaw } from 'vue';
import TaskCreateBrief from './TaskCreateBrief.vue';

// mobileweb/approvals.go allowlists the same.
export function mobileApprovalKinds(): ApprovalKinds {
  return {
    'task.create': taskCreateKind(markRaw(TaskCreateBrief)),
    'worktree.prepare': worktreePrepareKind(),
  };
}
