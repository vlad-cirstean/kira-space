<script setup lang="ts">
import AdeTaskSessionsGlyph from '@ade/AdeTaskSessionsGlyph.vue';
import { TASK_SESSIONS_TIP, type TaskSessions } from '@ade/board/taskSessions';
import { t } from '@theme/i18n';
import { computed } from 'vue';

const props = withDefaults(
  defineProps<{ sessions: TaskSessions; testid?: string; size?: 12 | 16 }>(),
  {
    testid: 'plan-sessions',
    size: 12,
  },
);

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
    :data-testid="testid"
  >
    <AdeTaskSessionsGlyph :sessions="sessions" :size="size" />
  </span>
</template>
