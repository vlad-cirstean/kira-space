import { t } from '@theme/i18n';
import type { ApprovalKindDef } from '@workbench/approvals/registry';
import { type Component, markRaw } from 'vue';
import { taskCreatePayloadSchema } from './payload';
import TaskCreateDetails from './TaskCreateDetails.vue';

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
