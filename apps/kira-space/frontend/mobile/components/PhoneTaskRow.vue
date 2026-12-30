<script setup lang="ts">
import AdeLastSaid from '@ade/sessions/AdeLastSaid.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Badge } from '@theme/components/ui/badge';
import type { PhoneTask } from '../state/usePhoneBoard';
import PhoneTaskCard from './PhoneTaskCard.vue';
import PhoneTaskChips from './PhoneTaskChips.vue';
import PhoneTaskPrs from './PhoneTaskPrs.vue';

// Same card as the desktop Plan.
defineProps<{ task: PhoneTask; nowMs: number }>();
</script>

<template>
  <li
    data-testid="plan-task"
    :data-task-id="task.task.id"
    :data-step="task.line.step"
    :data-done="task.entry?.done ? 'true' : undefined"
  >
    <PhoneTaskCard
      :task="task"
      link-testid="plan-task-link"
      jira-testid="plan-jira"
      title-testid="plan-task-title"
      :muted="task.entry?.done || task.task.kind === 'parked'"
    >
      <template #meta>
        <PhoneTaskChips :task="task" />
        <span v-if="task.meta" class="text-subtle" data-testid="plan-meta">{{ task.meta }}</span>
        <Badge v-for="repo in task.repos" :key="repo">{{ repo }}</Badge>
      </template>
      <template #trailing>
        <CodiconIcon name="chevron-right" :size="13" class="mt-1 shrink-0 text-subtle" />
      </template>
      <PhoneTaskPrs :branch-ids="task.task.branchIds" />
      <AdeLastSaid v-if="task.lastSaid" :session="task.lastSaid" testid="plan-last-said" />
      <span v-if="task.attention" class="text-kira-sm text-warn" data-testid="plan-attention">{{
        task.attention
      }}</span>
    </PhoneTaskCard>
  </li>
</template>
