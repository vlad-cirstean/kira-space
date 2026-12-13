<script setup lang="ts">
import { useKeptScroll } from '@workbench/behaviour/viewState';
import { useTemplateRef } from 'vue';
import AdeLinkStrip from '../links/AdeLinkStrip.vue';
import type { Task } from '../wire';
import AdeDetailsDiskBanner from './AdeDetailsDiskBanner.vue';
import AdeTaskChain from './AdeTaskChain.vue';
import type { TimelineBranch } from './taskTimeline';

// Archived tasks open it read-only.
const props = withDefaults(
  defineProps<{
    task: Task;
    branches: readonly TimelineBranch[];
    readonly?: boolean;
    /** False while mounted but hidden: the disk and artifacts queries pause, then refetch when
     * shown. */
    active?: boolean;
  }>(),
  { active: true },
);

const emit = defineEmits<{ openSession: [sessionId: string] }>();

const bodyEl = useTemplateRef<HTMLElement>('bodyEl');
useKeptScroll(() => `ade:activity:${props.task.id}`, bodyEl);
</script>

<template>
  <div
    ref="bodyEl"
    class="flex min-h-0 flex-1 flex-col gap-2 overflow-auto px-3 py-2"
    data-testid="ade-activity-tab"
  >
    <AdeDetailsDiskBanner :task-id="task.id" :readonly="readonly" :active="active" />
    <!-- An archived task has no Main tab, so its links show here. -->
    <AdeLinkStrip
      v-if="readonly"
      :task="props.task"
      mode="view"
      archived
      :active="active"
      @open-session="emit('openSession', $event)"
    />
    <AdeTaskChain
      :task="task"
      :branches="branches"
      :readonly="readonly"
      :active="active"
      @open-session="emit('openSession', $event)"
    />
  </div>
</template>
