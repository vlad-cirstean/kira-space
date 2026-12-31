<script setup lang="ts">
import { computed } from 'vue';
import { useTaskTimeline } from '../readQueries';
import AdeStepRail from './AdeStepRail.vue';

// Step rail of one task, shared by the desktop Main tab and the phone task screen. The caller's
// classes pad it.
const props = defineProps<{ taskId: string }>();

const timeline = useTaskTimeline(() => props.taskId);
const data = computed(() => timeline.data.value);
</script>

<template>
  <div v-if="data?.steps.length" class="flex flex-col" data-testid="ade-task-steps">
    <AdeStepRail
      :steps="data.steps"
      :total="{ closed: data.closed, total: data.total }"
      :playbook-found="data.playbookFound ?? false"
    />
  </div>
</template>
