<script setup lang="ts">
import { actorLabel, eventLine } from '@ade/details/timelineLine';
import { useTaskTimeline } from '@ade/readQueries';
import { useAdeDetailsListStore } from '@ade/state/adeDetailsList';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed } from 'vue';
import { usePhoneBoard } from '../state/usePhoneBoard';

// Read-only task events newest first as plain text, closed until opened: the phone's Details list.
// Same toggle state as the desktop Details Timeline toggle.
const props = defineProps<{ taskId: string }>();
const query = useTaskTimeline(() => props.taskId);
const { boardQuery } = usePhoneBoard();
const data = computed(() => query.data.value);
const list = useAdeDetailsListStore();
const events = computed(() => [...(data.value?.events ?? [])].reverse());

function statusName(id: string): string {
  return boardQuery.data.value?.statuses.find((s) => s.id === id)?.name ?? id;
}
</script>

<template>
  <Collapsible
    v-if="events.length"
    :open="list.showTimeline"
    data-testid="task-timeline"
    @update:open="list.setShowTimeline"
  >
    <SectionHeading
      collapsible
      class="min-h-touch"
      :label="t('common.timeline.label')"
      :count="events.length"
      :expanded="list.showTimeline"
      data-testid="task-timeline-toggle"
      @toggle="list.setShowTimeline(!list.showTimeline)"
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
</template>
