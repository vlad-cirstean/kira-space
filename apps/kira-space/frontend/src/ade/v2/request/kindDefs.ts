import { t } from '@theme/i18n';
import type { ApprovalKindDef } from '@workbench/approvals/registry';
import { type Component, markRaw } from 'vue';
import { taskCreatePayloadSchema, worktreePreparePayloadSchema } from './payload';
import TaskCreateDetails from './TaskCreateDetails.vue';
import WorktreePrepareBody from './WorktreePrepareBody.vue';

// Desktop renders the brief in the notes editor, a chunk the phone build cannot load, so each app
// injects `content`.
export function taskCreateKind(content: Component): ApprovalKindDef {
  return {
    content,
    details: markRaw(TaskCreateDetails),
    operation: () => t('space.ade.request.taskCreate.op.label'),
    requester: (item) =>
      [taskCreatePayloadSchema.parse(item.payload).parentTitle, item.origin.step]
        .filter(Boolean)
        .join(' · '),
  };
}

// Plain text only, so desktop and phone share the one body.
export function worktreePrepareKind(): ApprovalKindDef {
  return {
    content: markRaw(WorktreePrepareBody),
    operation: () => t('space.ade.request.worktreePrepare.op.label'),
    requester: (item) =>
      [worktreePreparePayloadSchema.parse(item.payload).taskTitle, item.origin.step]
        .filter(Boolean)
        .join(' · '),
  };
}
