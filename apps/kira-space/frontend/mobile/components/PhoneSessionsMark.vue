<script setup lang="ts">
import AdeTaskSessionsGlyph from '@ade/AdeTaskSessionsGlyph.vue';
import { TASK_SESSIONS_TIP, type TaskSessions } from '@ade/board/taskSessions';
import { t } from '@theme/i18n';
import { computed } from 'vue';

const props = defineProps<{ sessions: TaskSessions }>();

const tip = computed(() =>
  t(TASK_SESSIONS_TIP[props.sessions.state], { count: props.sessions.count }),
);
</script>

<template>
  <span
    class="inline-flex items-center text-muted-foreground"
    role="img"
    :aria-label="tip"
    :data-state="sessions.state"
    data-testid="plan-sessions"
  >
    <AdeTaskSessionsGlyph :sessions="sessions" :size="12" />
  </span>
</template>
