<script setup lang="ts">
import { useTaskTimeline } from '@ade/readQueries';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import PhoneListRow from './PhoneListRow.vue';
import PhoneSection from './PhoneSection.vue';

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
  <PhoneSection v-if="asks.length" :label="t('mobile.task.asks.title')">
    <PhoneListRow
      v-for="e in asks"
      :key="e.id"
      as="div"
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
    </PhoneListRow>
  </PhoneSection>
</template>
