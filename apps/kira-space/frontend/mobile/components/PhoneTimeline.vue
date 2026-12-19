<script setup lang="ts">
import { actorLabel, eventIcon, eventLine } from '@ade/details/timelineLine';
import AdeRow from '@ade/panel/AdeRow.vue';
import { useTaskTimeline } from '@ade/readQueries';
import { useAdeDetailsListStore } from '@ade/state/adeDetailsList';
import CodiconIcon from '@theme/CodiconIcon.vue';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Badge } from '@theme/components/ui/badge';
import { Collapsible, CollapsibleContent } from '@theme/components/ui/collapsible';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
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
          <div class="flex min-w-0 flex-1 flex-col gap-0.5 py-0.5">
            <span class="whitespace-normal">{{ eventLine(e) }}</span>
            <span :class="rowMeta"
              >{{ actorLabel(e.actor) }} · <RelativeTime :at="e.at" /><template
                v-if="e.reason || e.offRoute"
              >
                · {{ e.reason || t('space.ade.timeline.noReason.label') }}</template
              ></span
            >
            <span v-if="e.offRoute || e.kind === 'message'" class="flex flex-wrap gap-1.5">
              <Badge v-if="e.offRoute" variant="warn" data-testid="task-timeline-off-route">{{
                t('space.ade.timeline.offRoute.label')
              }}</Badge>
              <Badge v-if="e.kind === 'message'" data-testid="task-timeline-delivery">{{
                e.deliveredAt
                  ? t('space.ade.timeline.delivered.label')
                  : t('space.ade.timeline.queued.label')
              }}</Badge>
            </span>
          </div>
        </AdeRow>
      </ul>
    </CollapsibleContent>
  </Collapsible>
</template>
