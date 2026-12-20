<script setup lang="ts">
import { GROUND_CARD, GROUND_HEAD, TASK_EDGE, TASK_KEY, TASK_LEAD } from '@ade/plan/taskGrid';
import AdeLastSaid from '@ade/sessions/AdeLastSaid.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { bandStyle } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import { Card } from '@theme/components/ui/card';
import { cn } from '@theme/lib/utils';
import type { PhoneTask } from '../state/usePhoneBoard';
import PhoneSessionsMark from './PhoneSessionsMark.vue';
import PhoneTaskChips from './PhoneTaskChips.vue';
import PhoneTaskPrs from './PhoneTaskPrs.vue';

// One tap target: the whole card opens the task. Same card as the desktop Plan.
defineProps<{ task: PhoneTask; nowMs: number }>();
</script>

<template>
  <li
    data-testid="plan-task"
    :data-task-id="task.task.id"
    :data-step="task.line.step"
    :data-done="task.entry?.done ? 'true' : undefined"
  >
    <RouterLink
      :to="{ name: 'task', params: { taskId: task.task.id } }"
      class="block text-left no-underline"
      data-testid="plan-task-link"
    >
      <Card
        variant="section"
        :class="
          cn(
            'box-border flex min-h-touch min-w-0 flex-col overflow-hidden bg-chrome',
            TASK_EDGE,
            GROUND_CARD,
          )
        "
        :style="bandStyle(task.hue)"
      >
        <div :class="cn('flex items-start gap-1.5 px-2 py-1.5', GROUND_HEAD)">
          <span :class="TASK_LEAD">
            <PhoneSessionsMark v-if="task.sessions" :sessions="task.sessions" :size="16" />
          </span>
          <span class="flex min-w-0 flex-1 flex-col gap-1">
            <span class="flex items-start gap-1.5">
              <span
                :class="
                  cn(
                    'min-w-0 flex-1 text-kira-lg font-medium text-fg',
                    (task.entry?.done || task.task.kind === 'parked') && 'text-muted-foreground',
                  )
                "
                data-testid="plan-task-title"
                >{{
                  task.title
                }}</span
              >
              <span v-if="task.jira" :class="TASK_KEY" class="leading-6" data-testid="plan-jira">{{
                task.jira
              }}</span>
            </span>
            <span class="flex flex-wrap items-center gap-1.5 text-kira-sm">
              <PhoneTaskChips :task="task" />
              <span v-if="task.meta" class="text-subtle" data-testid="plan-meta">{{
                task.meta
              }}</span>
              <Badge v-for="repo in task.repos" :key="repo">{{ repo }}</Badge>
            </span>
          </span>
          <CodiconIcon name="chevron-right" :size="13" class="mt-1 shrink-0 text-subtle" />
        </div>
        <div class="flex flex-col gap-1 px-2 pb-1 empty:hidden">
          <PhoneTaskPrs :branch-ids="task.task.branchIds" />
          <AdeLastSaid v-if="task.lastSaid" :session="task.lastSaid" testid="plan-last-said" />
          <span v-if="task.attention" class="text-kira-sm text-warn" data-testid="plan-attention">{{
            task.attention
          }}</span>
        </div>
      </Card>
    </RouterLink>
  </li>
</template>
