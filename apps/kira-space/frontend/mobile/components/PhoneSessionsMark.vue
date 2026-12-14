<script setup lang="ts">
import AdeActivityIcon from '@ade/AdeActivityIcon.vue';
import type { TaskSessions } from '@ade/board/taskSessions';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';

const props = defineProps<{ sessions: TaskSessions }>();

const TIP = {
  input: 'space.ade.plan.card.sessionsInput.tooltip',
  running: 'space.ade.plan.card.sessionsRunning.tooltip',
  unseen: 'space.ade.plan.card.sessionsUnseen.tooltip',
  idle: 'space.ade.plan.card.sessionsIdle.tooltip',
  finished: 'space.ade.plan.card.sessionsFinished.tooltip',
} as const;
const tip = computed(() => t(TIP[props.sessions.state], { count: props.sessions.running }));
</script>

<template>
  <span
    class="inline-flex items-center gap-1 text-muted-foreground"
    role="img"
    :aria-label="tip"
    :data-state="sessions.state"
    data-testid="plan-sessions"
  >
    <AdeActivityIcon v-if="sessions.state === 'input'" kind="input" :size="14" bare />
    <AdeActivityIcon v-else-if="sessions.state === 'unseen'" kind="unseen" :size="14" bare />
    <AdeActivityIcon v-else-if="sessions.state === 'running'" kind="working" :size="14" bare />
    <AdeActivityIcon v-else-if="sessions.state === 'idle'" kind="idle" :size="14" bare />
    <CodiconIcon v-else name="check" :size="13" class="text-ok" />
    <span v-if="sessions.running > 1" class="tabular-nums">{{ sessions.running }}</span>
  </span>
</template>
