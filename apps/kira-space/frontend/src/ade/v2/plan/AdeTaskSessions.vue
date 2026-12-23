<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Button } from '@theme/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import AdeTaskSessionsGlyph from '../AdeTaskSessionsGlyph.vue';
import { TASK_SESSIONS_TIP, type TaskSessions } from '../board/taskSessions';
import { useAdeBoardUiStore } from '../state/adeBoardUi';

// Card indicator of agent sessions: needs input, running, finished unseen, open and none running,
// or no agent open; a click opens the Sessions tab.
const props = withDefaults(
  defineProps<{
    taskId: string;
    sessions: TaskSessions;
    size?: 'md' | 'lg';
    /** Session a click opens; none opens the task's Sessions tab. */
    sessionId?: string;
    testid?: string;
  }>(),
  { size: 'md', sessionId: '', testid: 'ade-card-sessions' },
);
// `lg`: the card head's two-line lead column.
const SIZE = {
  md: { button: 'h-4.5 min-w-4.5 px-0.5', icon: 12 },
  lg: { button: 'min-h-6 min-w-6 px-1', icon: 16 },
} as const;
const sz = computed(() => SIZE[props.size]);
const ui = useAdeBoardUiStore();

function open(): void {
  if (props.sessionId) ui.openSession({ taskId: props.taskId, sessionId: props.sessionId });
  else ui.openSessions(props.taskId);
}

function tip(): string {
  const { state, count } = props.sessions;
  return t(TASK_SESSIONS_TIP[state], { count });
}

function clickHint(): string {
  const { state } = props.sessions;
  if (props.sessionId && state !== 'input' && state !== 'unseen') {
    return t('space.ade.plan.card.sessionsOpenOne.tooltip');
  }
  if (state === 'input') return t('space.ade.plan.card.sessionsAnswer.tooltip');
  if (state === 'unseen') return t('space.ade.plan.card.sessionsResult.tooltip');
  return t('space.ade.plan.card.sessionsList.tooltip');
}
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <Button
        size="inline"
        type="button"
        variant="toolbar"
        :aria-label="tip()"
        class="shrink-0 gap-0.5 rounded-full border-0"
        :class="sz.button"
        :data-sessions="sessions.state"
        :data-testid="testid"
        @click.stop="open"
      >
        <AdeTaskSessionsGlyph :sessions="sessions" :size="sz.icon" />
      </Button>
    </TooltipTrigger>
    <TooltipContent><TooltipDetails :title="tip()" :hint="clickHint()" /></TooltipContent>
  </Tooltip>
</template>
