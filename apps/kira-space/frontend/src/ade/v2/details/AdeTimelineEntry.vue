<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { formatRelative } from '@workbench/behaviour/format';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { computed } from 'vue';
import { control } from '../../../bridge/control';
import AdeRow from '../panel/AdeRow.vue';
import { useOpenReviewWindow, useUndoAccept } from '../queries';
import { useBoard } from '../readQueries';
import { useAdeDialogsStore } from '../state/adeDialogs';
import { useMarkTrackedSeen } from '../updates/queries';
import { useTaskUpdates } from '../updates/useTaskUpdates';
import AdeLinkOpenExternal from './AdeLinkOpenExternal.vue';
import AdeOriginSession from './AdeOriginSession.vue';
import { STEP_MARKS } from './stepMarks';
import type { TimelineEvent } from './taskTimeline';
import { actorLabel } from './timelineLine';

// One task event, branch, artifact, task record or unseen tracked update.
const props = defineProps<{ event: TimelineEvent; taskId: string; archived?: boolean }>();
const emit = defineEmits<{ openSession: [sessionId: string] }>();

const { markArgs } = useTaskUpdates();
const markSeen = useMarkTrackedSeen();
const openReview = useOpenReviewWindow();
const board = useBoard();
const undo = useUndoAccept();
const dialogs = useAdeDialogsStore();
const undoError = computed(() => (undo.isError.value ? errorText(undo.error.value) : ''));

// Undo of a sub-task made without approval archives it, while it is still on the board.
const undoableChild = computed(() => {
  const r = props.event.record;
  if (props.archived || r?.kind !== 'auto.accept' || !r.childId) return '';
  return board.data.value?.tasks.some((x) => x.id === r.childId) ? r.childId : '';
});

const ICONS: Record<TimelineEvent['type'], string> = {
  created: 'add',
  branch: 'git-branch',
  artifact: 'link',
  update: 'bell-dot',
  'steps.set': 'list-ordered',
  'step.enter': 'arrow-right',
  'step.goto': 'arrow-swap',
  'step.finish': 'check',
  'workflow.pick': 'type-hierarchy',
  'status.set': 'tag',
  divergence: 'git-compare',
  spawn: 'rocket',
  restart: 'refresh',
  'stop.reminder': 'bell',
  'auto.accept': 'check-all',
  'auto.undo': 'discard',
  'kind.change': 'git-pull-request',
  push: 'cloud-upload',
  'sandbox.denied': 'shield',
  'sandbox.set': 'shield',
  'sandbox.ack': 'check',
  message: 'mail',
  'session.start': 'play',
  'session.end': 'debug-stop',
  'session.finished': 'pass',
  'session.input': 'question',
  'session.compact': 'fold',
  'reminder.sent': 'bell',
  'pr.open': 'git-pull-request',
  'pr.merge': 'git-merge',
  'ci.change': 'pass',
};

const icon = computed(() => {
  const outcome = props.event.record?.outcome;
  if (props.event.type === 'step.finish' && outcome) return STEP_MARKS[outcome].icon;
  if (failedKira.value) return 'error';
  return ICONS[props.event.type];
});

const record = computed(() => props.event.record);
// A failed CI change or a crashed session reads as an error.
const failedKira = computed(
  () => record.value?.status === 'failed' || record.value?.ended === 'crashed',
);

function openLink(e: MouseEvent): void {
  e.preventDefault();
  fireAndForget(control.openExternal(props.event.url), 'ade.timeline');
}

function seen(itemKey: string): void {
  markSeen.mutate(markArgs(props.taskId, [itemKey]));
}
</script>

<template>
  <AdeRow
    as="div"
    :label="formatRelative(event.at)"
    data-testid="ade-details-timeline-entry"
    data-kind="event"
    :data-event="event.type"
    :data-off-route="record?.offRoute ? 'true' : undefined"
    :data-status="record?.status ?? record?.ended"
  >
    <template #lead><CodiconIcon :name="icon" :size="13" /></template>
    <template v-if="event.update">
      <span
        class="min-w-0 flex-1 truncate"
        :class="rowMeta"
        :data-testid="`ade-task-update-${event.update.itemKey}`"
        >{{
          event.label
        }}</span
      >
    </template>
    <template v-else-if="record">
      <span class="min-w-0 truncate">{{ event.label }}</span>
      <span class="shrink-0" :class="rowMeta">{{ actorLabel(record.actor) }}</span>
      <span v-if="record.reason || record.offRoute" class="min-w-0 truncate" :class="rowMeta">{{
        record.reason || t('space.ade.timeline.noReason.label')
      }}</span>
      <TextTooltip v-if="record.offRoute" :text="t('space.ade.timeline.offRoute.tooltip')"
        ><Badge variant="warn" data-testid="ade-timeline-off-route">{{
          t('space.ade.timeline.offRoute.label')
        }}</Badge></TextTooltip
      >
      <Badge v-if="record.kind === 'message'" data-testid="ade-timeline-delivery">{{
        record.deliveredAt
          ? t('space.ade.timeline.delivered.label')
          : t('space.ade.timeline.queued.label')
      }}</Badge>
    </template>
    <template v-else>
      <a v-if="event.url" :href="event.url" class="min-w-0 truncate text-info" @click="openLink">{{
        event.label
      }}</a>
      <span v-else class="min-w-0 truncate">{{ event.label }}</span>
    </template>
    <template #actions>
      <Button
        v-if="event.update && !archived"
        variant="toolbar"
        size="kira"
        :data-testid="`ade-task-update-seen-${event.update.itemKey}`"
        @click="seen(event.update.itemKey)"
        ><CodiconIcon name="check" :size="13" />{{ t('space.ade.updates.markSeen.label') }}</Button
      >
      <Button
        v-if="record?.kind === 'message' && record.to === 'user' && record.branchId"
        variant="toolbar"
        size="kira"
        data-testid="ade-timeline-open-review"
        :pending="openReview.isPending.value"
        @click="openReview.mutate({ branchId: record.branchId })"
        ><CodiconIcon name="comment-discussion" :size="13" />{{
          t('space.ade.timeline.openReview.label')
        }}</Button
      >
      <Button
        v-if="!archived && record?.kind === 'auto.accept' && record.undoable && !record.undone"
        variant="toolbar"
        size="kira"
        data-testid="ade-timeline-undo"
        :pending="undo.isPending.value"
        @click="undo.mutate({ taskId, eventId: record.id })"
        ><CodiconIcon name="discard" :size="13" />{{ t('space.ade.timeline.undo.label') }}</Button
      >
      <span
        v-if="undoError"
        class="text-error"
        :class="rowMeta"
        data-testid="ade-timeline-undo-error"
        >{{
          undoError
        }}</span
      >
      <Button
        v-if="undoableChild"
        variant="toolbar"
        size="kira"
        data-testid="ade-timeline-undo"
        @click="dialogs.archive(undoableChild)"
        ><CodiconIcon name="discard" :size="13" />{{ t('space.ade.timeline.undo.label') }}</Button
      >
      <AdeLinkOpenExternal :url="event.url" />
      <AdeOriginSession
        :task-id="taskId"
        :session-id="event.sessionId"
        :archived="archived"
        @open="emit('openSession', $event)"
      />
    </template>
  </AdeRow>
</template>
