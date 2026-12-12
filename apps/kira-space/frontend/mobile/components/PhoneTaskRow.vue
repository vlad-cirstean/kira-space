<script setup lang="ts">
import AdeOrchestratorState from '@ade/AdeOrchestratorState.vue';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { BAND, bandStyle } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import { Progress } from '@theme/components/ui/progress';
import { formatPercent } from '@theme/format';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import { computed } from 'vue';
import { runText } from '../state/runText';
import type { PhoneTask } from '../state/usePhoneBoard';
import PhoneSessionsMark from './PhoneSessionsMark.vue';
import PhoneTaskChips from './PhoneTaskChips.vue';
import PhoneTaskPrs from './PhoneTaskPrs.vue';

// One tap target: the whole row opens the task.
const props = defineProps<{ task: PhoneTask; nowMs: number }>();
const run = computed(() => (props.task.run ? runText(props.task.run, props.nowMs) : ''));
const failed = computed(
  () => props.task.run?.state === 'failed' || props.task.run?.state === 'stuck',
);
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
          <span v-if="task.progress.label" class="text-muted-foreground" data-testid="plan-step">{{
            task.progress.label
          }}</span>
          <span v-if="task.meta" class="text-subtle" data-testid="plan-meta">{{ task.meta }}</span>
          <Badge v-for="repo in task.repos" :key="repo">{{ repo }}</Badge>
          <AdeOrchestratorState :task="task.task" />
          <Badge v-if="task.task.needsYou" variant="warn" data-testid="plan-needs-you">{{
            t('common.needsYou.status')
          }}</Badge>
          <Badge v-if="task.jira" variant="info" data-testid="plan-jira">{{ task.jira }}</Badge>
        </span>
        <PhoneTaskPrs :branch-ids="task.task.branchIds" />
        <span
          v-if="task.sessions || task.run"
          class="flex flex-wrap items-center gap-x-3 gap-y-1 text-kira-sm"
        >
          <PhoneSessionsMark v-if="task.sessions" :sessions="task.sessions" />
          <span
            v-if="task.run"
            :class="failed ? 'text-error' : 'text-muted-foreground'"
            :data-state="task.run.state"
            data-testid="plan-run"
            >{{
              run
            }}</span
          >
        </span>
        <span
          v-if="task.run?.reason"
          class="text-kira-sm text-error"
          data-testid="plan-run-reason"
          >{{
            task.run.reason
          }}</span
        >
        <span v-if="task.progress.showBar" class="flex items-center gap-2">
          <Progress :model-value="task.progress.percent" />
          <span class="text-kira-sm text-fg">{{ formatPercent(task.progress.percent) }}</span>
        </span>
        <span v-if="task.attention" class="text-kira-sm text-warn" data-testid="plan-attention">{{
          task.attention
        }}</span>
      </span>
      <CodiconIcon name="chevron-right" :size="13" class="mt-1 shrink-0 text-subtle" />
    </RouterLink>
  </li>
</template>
