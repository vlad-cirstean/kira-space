<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { computed } from 'vue';
import AdeActivityIcon from './AdeActivityIcon.vue';
import type { TaskSessions } from './board/taskSessions';

// Agent glyph of a set of sessions, a task's or one branch's: `!` input, green dot running, ringed
// blue dot unseen, green check open and none running, empty grey circle no agent open. The count
// shows for running and open.
const props = defineProps<{ sessions: TaskSessions; size: 12 | 16 }>();

const showCount = computed(
  () =>
    (props.sessions.state === 'running' || props.sessions.state === 'open') &&
    props.sessions.count > 1,
);
const ACTIVITY = { input: 'input', running: 'working', unseen: 'unseen' } as const;
const activity = computed(() => {
  const { state } = props.sessions;
  return state === 'input' || state === 'running' || state === 'unseen' ? ACTIVITY[state] : null;
});
const glyph = computed(() => {
  const { state } = props.sessions;
  if (activity.value) return activity.value;
  return state === 'open' ? 'check' : 'circle';
});
</script>

<template>
  <span class="inline-flex items-center gap-0.5" :data-glyph="glyph">
    <AdeActivityIcon v-if="activity" :kind="activity" :size="size" bare />
    <CodiconIcon v-else-if="sessions.state === 'open'" name="check" :size="size" class="text-ok" />
    <CodiconIcon v-else name="circle-large-outline" :size="size" class="text-subtle" />
    <span
      v-if="showCount"
      data-testid="task-sessions-count"
      class="tabular-nums"
      :class="size === 16 ? 'text-kira-md' : 'text-kira-sm'"
      >{{
        sessions.count
      }}</span
    >
  </span>
</template>
