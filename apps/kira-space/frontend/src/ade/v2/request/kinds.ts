import type { ApprovalKinds } from '@workbench/approvals/registry';
import { markRaw } from 'vue';
import { detailsEditKind, taskCreateKind } from './kindDefs';
import TaskCreateBody from './TaskCreateBody.vue';

// P520: Space's approval kinds (internal/approvals Kind* constants). The shared surface supplies the
// chrome; one task.create item is one orchestrator request for a child task.
export function spaceApprovalKinds(): ApprovalKinds {
  return {
    'details.edit': detailsEditKind(),
    'task.create': taskCreateKind(markRaw(TaskCreateBody)),
  };
}
