<script setup lang="ts">
import AdeStepRail from '@ade/details/AdeStepRail.vue';
import { actorLabel, eventLine, useTimelineOpen } from '@ade/details/timelineLine';
import { useTaskTimeline } from '@ade/readQueries';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Badge } from '@theme/components/ui/badge';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed } from 'vue';
import { usePhoneBoard } from '../state/usePhoneBoard';

// Read-only: the step rail, then the events newest first as plain text, closed until opened.
const props = defineProps<{ taskId: string }>();
const query = useTaskTimeline(() => props.taskId);
const { boardQuery } = usePhoneBoard();
const data = computed(() => query.data.value);
const open = useTimelineOpen();
const events = computed(() => [...(data.value?.events ?? [])].reverse());

function statusName(id: string): string {
  return boardQuery.data.value?.statuses.find((s) => s.id === id)?.name ?? id;
}
</script>

<template>
  <div
    v-if="data && (data.steps.length || data.events.length || data.needsYou)"
    data-testid="task-timeline"
  >
    <div v-if="data.steps.length || data.needsYou" class="px-3 py-2">
      <AdeStepRail :steps="data.steps" :total="{ closed: data.closed, total: data.total }">
        <template #actions>
          <Badge v-if="data.needsYou" variant="warn" data-testid="task-needs-you">{{
            t('common.needsYou.status')
          }}</Badge>
        </template>
      </AdeStepRail>
    </div>
    <Collapsible v-if="data.events.length" v-model:open="open">
      <SectionHeading
        collapsible
        class="min-h-touch"
        :label="t('common.timeline.label')"
        :count="events.length"
        :expanded="open"
        data-testid="task-timeline-toggle"
        @toggle="open = !open"
      />
      <CollapsibleContent class="px-3 py-2">
        <ul class="m-0 flex list-none flex-col gap-1 p-0 text-kira-sm">
          <li
            v-for="e in events"
            :key="e.id"
            class="flex flex-col"
            data-testid="task-timeline-event"
            :data-kind="e.kind"
            :data-off-route="e.offRoute ? 'true' : undefined"
          >
            <span>{{ eventLine(e, statusName) }}</span>
            <span class="text-subtle"
              >{{ actorLabel(e.actor) }} · <RelativeTime :at="e.at" /><template v-if="e.offRoute">
                · {{ t('space.ade.timeline.offRoute.label') }}:
                {{ e.reason || t('space.ade.timeline.noReason.label') }}</template
              ><template v-else-if="e.reason"> · {{ e.reason }}</template
              ><template v-if="e.kind === 'message'">
                ·
                {{
                  e.deliveredAt
                    ? t('space.ade.timeline.delivered.label')
                    : t('space.ade.timeline.queued.label')
                }}</template
              ></span
            >
          </li>
        </ul>
      </CollapsibleContent>
    </Collapsible>
  </div>
</template>
