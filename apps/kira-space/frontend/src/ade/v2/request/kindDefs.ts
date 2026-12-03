import { t } from '@theme/i18n';
import type { ApprovalKindDef } from '@workbench/approvals/registry';
import { type Component, markRaw } from 'vue';
import DetailsEditBody from './DetailsEditBody.vue';
import { detailsEditPayloadSchema, taskCreatePayloadSchema } from './payload';
import TaskCreateDetails from './TaskCreateDetails.vue';

// Space's approval kind defs, shared by the desktop and the phone. The task.create body differs:
// the desktop renders the brief in the notes editor (a bridge-importing chunk the phone build
// cannot load), so each app injects its own `content`.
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

export function detailsEditKind(): ApprovalKindDef {
  return {
    content: markRaw(DetailsEditBody),
    operation: (item) =>
      t('space.ade.detailsEdit.op.label', {
        count: detailsEditPayloadSchema.parse(item.payload).items.length,
      }),
    requester: (item) => detailsEditPayloadSchema.parse(item.payload).taskTitle,
  };
}
