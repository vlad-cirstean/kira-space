<script setup lang="ts">
import AdeActivityIcon from '@ade/AdeActivityIcon.vue';
import { TASK_SESSIONS_GLYPH, TASK_SESSIONS_TIP, type TaskSessions } from '@ade/board/taskSessions';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';

const props = defineProps<{ sessions: TaskSessions }>();

const glyph = computed(() => TASK_SESSIONS_GLYPH[props.sessions.state]);
const tip = computed(() =>
  t(TASK_SESSIONS_TIP[props.sessions.state], { count: props.sessions.running }),
);
</script>

<template>
  <span
    class="inline-flex items-center gap-1 text-muted-foreground"
    role="img"
    :aria-label="tip"
    :data-state="sessions.state"
    data-testid="plan-sessions"
  >
    <AdeActivityIcon v-if="glyph" :kind="glyph" :size="14" bare />
    <CodiconIcon v-else name="check" :size="13" class="text-ok" />
    <span v-if="sessions.running > 1" class="tabular-nums">{{ sessions.running }}</span>
  </span>
</template>
