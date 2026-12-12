<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import InlineState from '@theme/components/InlineState.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { formatRelative } from '@workbench/behaviour/format';
import { computed } from 'vue';
import AdeStepRail from '../details/AdeStepRail.vue';
import { actorLabel, eventLine } from '../details/timelineLine';
import { usePlanModel } from '../plan/usePlanModel';
import { useTaskTimeline } from '../readQueries';
import { useMarkTrackedSeen } from '../updates/queries';
import { useTaskUpdates } from '../updates/useTaskUpdates';
import type { TimelineEvent, TrackedUpdate } from '../wire';
import AdeRow from './AdeRow.vue';

// Top of the Main tab: the step rail, then the timeline newest first. Tracked updates are rows of
// the same list.
const props = defineProps<{ taskId: string }>();

const timeline = useTaskTimeline(() => props.taskId);
const { model } = usePlanModel();
const { byTask, describe, markArgs } = useTaskUpdates();
const markSeen = useMarkTrackedSeen();

const data = computed(() => timeline.data.value);
const updates = computed(() => byTask.value.get(props.taskId) ?? []);

type Entry =
  | { key: string; at: number; event: TimelineEvent }
  | { key: string; at: number; update: TrackedUpdate };

const entries = computed<Entry[]>(() =>
  [
    ...(data.value?.events ?? []).map((event): Entry => ({ key: event.id, at: event.at, event })),
    ...updates.value.map(
      (update): Entry => ({ key: `update:${update.itemKey}`, at: update.observedAt, update }),
    ),
  ].sort((a, b) => b.at - a.at),
);

function statusName(id: string): string {
  return model.value?.board.statuses.find((s) => s.id === id)?.name ?? id;
}

function seen(itemKeys: string[]): void {
  markSeen.mutate(markArgs(props.taskId, itemKeys));
}
</script>

<template>
  <div class="flex flex-col gap-1.5 px-1.5" data-testid="ade-main-timeline">
    <div class="flex flex-wrap items-center gap-2">
      <AdeStepRail
        v-if="data?.steps.length"
        :steps="data.steps"
        :total="{ closed: data.closed, total: data.total }"
        class="min-w-0 flex-1"
      />
      <Badge v-if="data?.needsYou" variant="warn" data-testid="ade-needs-you">{{
        t('common.needsYou.status')
      }}</Badge>
    </div>
    <SectionHeading v-if="entries.length" flush :label="t('common.timeline.label')">
      <Button
        v-if="updates.length"
        variant="toolbar"
        size="kira"
        data-testid="ade-task-updates-seen-all"
        @click="seen([])"
        ><CodiconIcon name="check" :size="13" />
        {{ t('space.ade.updates.markAllSeen.label') }}</Button
      >
    </SectionHeading>
    <InlineState v-else kind="empty" data-testid="ade-timeline-empty">{{
      t('space.ade.timeline.empty.hint')
    }}</InlineState>
    <template v-for="e in entries" :key="e.key">
      <AdeRow
        v-if="'event' in e"
        as="div"
        :label="formatRelative(e.at)"
        data-testid="ade-timeline-event"
        :data-kind="e.event.kind"
        :data-off-route="e.event.offRoute ? 'true' : undefined"
      >
        <span class="min-w-0 truncate">{{ eventLine(e.event, statusName) }}</span>
        <span class="shrink-0" :class="rowMeta">{{ actorLabel(e.event.actor) }}</span>
        <span v-if="e.event.reason || e.event.offRoute" class="min-w-0 truncate" :class="rowMeta">{{
          e.event.reason || t('space.ade.timeline.noReason.label')
        }}</span>
        <TextTooltip v-if="e.event.offRoute" :text="t('space.ade.timeline.offRoute.tooltip')"
          ><Badge variant="warn" data-testid="ade-timeline-off-route">{{
            t('space.ade.timeline.offRoute.label')
          }}</Badge></TextTooltip
        >
        <Badge v-if="e.event.kind === 'message'" data-testid="ade-timeline-delivery">{{
          e.event.deliveredAt
            ? t('space.ade.timeline.delivered.label')
            : t('space.ade.timeline.queued.label')
        }}</Badge>
      </AdeRow>
      <AdeRow
        v-else
        as="div"
        :label="formatRelative(e.at)"
        :data-testid="`ade-task-update-${e.update.itemKey}`"
      >
        <span class="min-w-0 flex-1 truncate" :class="rowMeta">{{ describe(e.update) }}</span>
        <template #actions>
          <Button
            variant="toolbar"
            size="kira"
            :data-testid="`ade-task-update-seen-${e.update.itemKey}`"
            @click="seen([e.update.itemKey])"
            ><CodiconIcon name="check" :size="13" />{{
              t('space.ade.updates.markSeen.label')
            }}</Button
          >
        </template>
      </AdeRow>
    </template>
  </div>
</template>
