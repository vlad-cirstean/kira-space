<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { formatRelative } from '@workbench/behaviour/format';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { computed } from 'vue';
import { control } from '../../../bridge/control';
import AdeRow from '../panel/AdeRow.vue';
import { useOpenReviewWindow } from '../queries';
import { useBoard } from '../readQueries';
import { useAdeDialogsStore } from '../state/adeDialogs';
import AdeLinkOpenExternal from './AdeLinkOpenExternal.vue';
import AdeOriginSession from './AdeOriginSession.vue';
import AdeTimelineRecordBody from './AdeTimelineRecordBody.vue';
import type { TimelineEvent } from './taskTimeline';
import { eventIcon } from './timelineLine';

// One task event, branch, artifact or task record.
const props = defineProps<{ event: TimelineEvent; taskId: string; archived?: boolean }>();
const emit = defineEmits<{ openSession: [sessionId: string] }>();

const openReview = useOpenReviewWindow();
const board = useBoard();
const dialogs = useAdeDialogsStore();

// Undo of a sub-task made without approval archives it, while it is still on the board.
const undoableChild = computed(() => {
  const r = props.event.record;
  if (props.archived || r?.kind !== 'auto.accept' || !r.childId) return '';
  return board.data.value?.tasks.some((x) => x.id === r.childId) ? r.childId : '';
});

const icon = computed(() => eventIcon(props.event.type, props.event.record));

const record = computed(() => props.event.record);

function openLink(e: MouseEvent): void {
  e.preventDefault();
  fireAndForget(control.openExternal(props.event.url), 'ade.timeline');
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
    <template v-if="record">
      <AdeTimelineRecordBody :record="record" />
    </template>
    <template v-else>
      <a v-if="event.url" :href="event.url" class="min-w-0 truncate text-info" @click="openLink">{{
        event.label
      }}</a>
      <span v-else class="min-w-0 truncate">{{ event.label }}</span>
    </template>
    <template #actions>
      <Button
        v-if="record?.kind === 'message' && record.to === 'user' && record.branchId"
        variant="toolbar"
        size="kira"
        data-testid="ade-timeline-open-review"
        :pending="openReview.isPending.value"
        @click="openReview.mutate({ branchId: record.branchId, taskId })"
        ><CodiconIcon name="comment-discussion" :size="13" />{{
          t('space.ade.timeline.openReview.label')
        }}</Button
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
