import type { ApprovalKinds } from '@workbench/approvals/registry';
import { markRaw } from 'vue';
import { detailsEditKind, taskCreateKind } from './kindDefs';
import TaskCreateBody from './TaskCreateBody.vue';

// Mirrors the internal/approvals Kind* constants.
export function spaceApprovalKinds(): ApprovalKinds {
  return {
    'details.edit': detailsEditKind(),
    'task.create': taskCreateKind(markRaw(TaskCreateBody)),
  };
}
