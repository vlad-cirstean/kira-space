<script setup lang="ts">
import AdeLastSaid from '@ade/sessions/AdeLastSaid.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { BAND, bandStyle } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import { cn } from '@theme/lib/utils';
import type { PhoneTask } from '../state/usePhoneBoard';
import PhoneSessionsMark from './PhoneSessionsMark.vue';
import PhoneTaskChips from './PhoneTaskChips.vue';
import PhoneTaskPrs from './PhoneTaskPrs.vue';

// One tap target: the whole row opens the task.
defineProps<{ task: PhoneTask; nowMs: number }>();
</script>

<template>
  <li
    class="border-b border-border"
    data-testid="plan-task"
    :data-task-id="task.task.id"
    :data-status="task.status.text"
    :data-done="task.entry?.done ? 'true' : undefined"
  >
    <RouterLink
      :to="{ name: 'task', params: { taskId: task.task.id } }"
      :class="
        cn(
          'flex w-full items-start gap-3 px-3 py-3 text-left no-underline',
          BAND,
          task.entry?.done && 'text-muted-foreground',
        )
      "
      :style="bandStyle(task.hue)"
      data-testid="plan-task-link"
    >
      <span class="flex min-w-0 flex-1 flex-col gap-1">
        <span class="text-kira-md" data-testid="plan-task-title">{{ task.title }}</span>
        <span class="flex flex-wrap items-center gap-1.5 text-kira-sm">
          <PhoneTaskChips :task="task" />
          <span v-if="task.meta" class="text-subtle" data-testid="plan-meta">{{ task.meta }}</span>
          <Badge v-for="repo in task.repos" :key="repo">{{ repo }}</Badge>
          <Badge v-if="task.jira" variant="info" data-testid="plan-jira">{{ task.jira }}</Badge>
        </span>
        <PhoneTaskPrs :branch-ids="task.task.branchIds" />
        <span v-if="task.sessions" class="flex flex-wrap items-center gap-x-3 gap-y-1 text-kira-sm">
          <PhoneSessionsMark :sessions="task.sessions" />
        </span>
        <AdeLastSaid v-if="task.lastSaid" :session="task.lastSaid" testid="plan-last-said" />
        <span v-if="task.attention" class="text-kira-sm text-warn" data-testid="plan-attention">{{
          task.attention
        }}</span>
      </span>
      <CodiconIcon name="chevron-right" :size="13" class="mt-1 shrink-0 text-subtle" />
    </RouterLink>
  </li>
</template>
