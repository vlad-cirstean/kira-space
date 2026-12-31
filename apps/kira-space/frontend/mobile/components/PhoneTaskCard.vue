<script setup lang="ts">
import { GROUND_CARD, GROUND_HEAD, TASK_EDGE, TASK_KEY, TASK_LEAD } from '@ade/plan/taskGrid';
import { bandStyle } from '@theme/colour';
import { Card } from '@theme/components/ui/card';
import { cn } from '@theme/lib/utils';
import type { PhoneTask } from '../state/usePhoneBoard';
import PhoneSessionsMark from './PhoneSessionsMark.vue';

// A task as a tap target, on the Plan and the Later shelves. The link's hit area covers the whole
// card; `handle` stays above it.
defineProps<{
  task: PhoneTask;
  linkTestid: string;
  jiraTestid: string;
  titleTestid?: string;
  muted?: boolean;
}>();
</script>

<template>
  <Card
    variant="section"
    :class="cn('relative box-border min-h-touch overflow-hidden bg-chrome', TASK_EDGE, GROUND_CARD)"
    :style="bandStyle(task.hue)"
  >
    <div :class="cn('flex items-start', GROUND_HEAD)">
      <RouterLink
        :to="{ name: 'task', params: { taskId: task.task.id } }"
        class="flex min-h-touch min-w-0 flex-1 items-start gap-1.5 px-2 py-1.5 text-left text-fg no-underline after:absolute after:inset-0"
        :data-testid="linkTestid"
      >
        <span :class="TASK_LEAD">
          <PhoneSessionsMark v-if="task.sessions" :sessions="task.sessions" :size="16" />
        </span>
        <span class="flex min-w-0 flex-1 flex-col gap-1">
          <span class="flex items-start gap-1.5">
            <span
              :class="
                cn(
                  'min-w-0 flex-1 text-kira-lg font-medium text-fg',
                  muted && 'text-muted-foreground',
                )
              "
              :data-testid="titleTestid"
              >{{
                task.title
              }}</span
            >
            <span v-if="task.jira" :class="TASK_KEY" class="leading-6" :data-testid="jiraTestid">{{
              task.jira
            }}</span>
          </span>
          <span class="flex flex-wrap items-center gap-1.5 text-kira-sm"><slot name="meta" /></span>
        </span>
        <slot name="trailing" />
      </RouterLink>
      <div v-if="$slots.handle" class="relative z-1 shrink-0"><slot name="handle" /></div>
    </div>
    <div class="flex flex-col gap-1 px-2 pb-1 empty:hidden"><slot /></div>
  </Card>
</template>
