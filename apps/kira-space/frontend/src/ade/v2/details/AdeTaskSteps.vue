<script setup lang="ts">
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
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
  <div
    v-if="data && (data.steps.length || data.needsYou)"
    class="flex flex-col"
    data-testid="ade-task-steps"
  >
    <AdeStepRail
      :steps="data.steps"
      :total="{ closed: data.closed, total: data.total }"
      :playbook-found="data.playbookFound ?? false"
    >
      <template #actions>
        <Badge v-if="data.needsYou" variant="warn" data-testid="ade-needs-you">{{
          t('common.needsYou.status')
        }}</Badge>
      </template>
    </AdeStepRail>
  </div>
</template>
