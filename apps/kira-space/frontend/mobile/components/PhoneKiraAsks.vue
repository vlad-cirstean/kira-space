<script setup lang="ts">
import { useTaskTimeline } from '@ade/readQueries';
import SectionHeading from '@theme/components/SectionHeading.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';

// Messages to the user the orchestrator or user has not answered yet: Kira's give-up note and
// review asks. The review itself, with its diff, opens on the computer.
const props = defineProps<{ taskId: string }>();
const query = useTaskTimeline(() => props.taskId);

const asks = computed(() => {
  const events = query.data.value?.events ?? [];
  // Any later orchestrator or user event answers a message, as the backend's needs-you does.
  const answered = events.findLastIndex(
    (e) => e.actor.role === 'orchestrator' || e.actor.role === 'user',
  );
  return events.filter((e, i) => i >= answered && e.kind === 'message' && e.to === 'user');
});
</script>

<template>
  <template v-if="asks.length">
    <div class="px-1.5 pt-3"><SectionHeading :label="t('mobile.task.asks.title')" /></div>
    <div
      v-for="e in asks"
      :key="e.id"
      class="flex flex-col gap-1 border-b border-border px-3 py-3"
      data-testid="task-ask"
      :data-from="e.actor.role"
    >
      <span class="text-kira-md text-warn">{{ e.text }}</span>
      <span
        v-if="e.branch"
        class="text-kira-sm text-muted-foreground"
        data-testid="task-ask-open"
        >{{
          t('mobile.task.asks.openOnComputer.hint', { branch: e.branch })
        }}</span
      >
    </div>
  </template>
</template>
