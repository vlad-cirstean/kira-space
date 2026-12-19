<script setup lang="ts">
import AdeTimelineRecordBody from '@ade/details/AdeTimelineRecordBody.vue';
import { eventIcon } from '@ade/details/timelineLine';
import AdeRow from '@ade/panel/AdeRow.vue';
import { useTaskTimeline } from '@ade/readQueries';
import { useAdeDetailsListStore } from '@ade/state/adeDetailsList';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed } from 'vue';

// Read-only task events newest first, closed until opened: the phone's Activity list.
// Same toggle state as the desktop Activity Timeline toggle.
const props = defineProps<{ taskId: string }>();
const query = useTaskTimeline(() => props.taskId);
const data = computed(() => query.data.value);
const list = useAdeDetailsListStore();
const events = computed(() => [...(data.value?.events ?? [])].reverse());
</script>

<template>
  <Collapsible
    v-if="events.length"
    :open="list.showTimeline"
    data-testid="task-timeline"
    @update:open="list.setShowTimeline"
  >
    <div class="px-1.5 pt-3">
      <SectionHeading
        collapsible
        class="min-h-touch"
        :label="t('common.timeline.label')"
        :count="events.length"
        :expanded="list.showTimeline"
        data-testid="task-timeline-toggle"
        @toggle="list.setShowTimeline(!list.showTimeline)"
      />
    </div>
    <CollapsibleContent class="px-3 py-2">
      <ul class="m-0 flex list-none flex-col gap-1 p-0">
        <AdeRow
          v-for="e in events"
          :key="e.id"
          as="li"
          data-testid="task-timeline-event"
          :data-kind="e.kind"
          :data-status="e.status ?? e.ended"
          :data-off-route="e.offRoute ? 'true' : undefined"
        >
          <template #lead><CodiconIcon :name="eventIcon(e.kind, e)" :size="13" /></template>
          <div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-1.5 gap-y-0.5 py-0.5">
            <AdeTimelineRecordBody :record="e" wrap>
              <template #at><RelativeTime :at="e.at" /></template>
            </AdeTimelineRecordBody>
          </div>
        </AdeRow>
      </ul>
    </CollapsibleContent>
  </Collapsible>
</template>
