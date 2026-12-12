<script setup lang="ts">
import AdeOrchestratorState from '@ade/AdeOrchestratorState.vue';
import KeyValueList from '@theme/components/KeyValueList.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { PhoneTask } from '../state/usePhoneBoard';

// Status, schedule, estimate, workflow, parent and repos as a definition list.
const props = defineProps<{
  task: PhoneTask;
  parent: { id: string; title: string } | null;
}>();

const schedule = computed(() => {
  if (props.task.shelf === 'later') return t('common.later.label');
  if (props.task.shelf === 'backlog') return t('space.common.backlog.label');
  return [props.task.bandLabel, props.task.meta].filter(Boolean).join(' · ');
});
</script>

<template>
  <div class="px-3 py-3">
    <KeyValueList data-testid="task-facts">
      <dt class="text-muted-foreground">{{ t('common.field.status.label') }}</dt>
      <dd class="m-0" data-testid="task-fact-status">
        {{ task.status.text
        }}<span
          v-if="task.status.waitingOn"
          class="block text-kira-sm text-subtle"
          data-testid="task-fact-waiting-on"
          >{{
            task.status.waitingOn
          }}</span
        >
      </dd>
      <dt class="text-muted-foreground">{{ t('automations.schedule.title.label') }}</dt>
      <dd class="m-0" data-testid="task-fact-schedule">
        {{ schedule }}
      </dd>
      <dt class="text-muted-foreground">{{ t('space.ade.estimate.field.label') }}</dt>
      <dd class="m-0" data-testid="task-fact-estimate">
        {{ task.task.est || t('common.state.none.option') }}
      </dd>
      <template v-if="task.workflow">
        <dt class="text-muted-foreground">{{ t('space.common.workflow.label') }}</dt>
        <dd class="m-0" data-testid="task-fact-workflow">
          {{ task.workflow.name
          }}<span v-if="task.progress.label"> · {{ task.progress.label }}</span>
          <span v-if="task.task.workflowOutdated" class="block text-kira-sm text-warn">{{
            t('space.ade.workflowBlock.outdatedHint.hint')
          }}</span>
        </dd>
      </template>
      <template v-if="parent">
        <dt class="text-muted-foreground">{{ t('mobile.task.facts.parent.label') }}</dt>
        <dd class="m-0">
          <RouterLink
            :to="{ name: 'task', params: { taskId: parent.id } }"
            data-testid="task-parent"
            >{{
              parent.title
            }}</RouterLink
          >
        </dd>
      </template>
      <template v-if="task.task.orchestrator.state !== 'down' && task.task.orchestrator.waiting">
        <dt class="text-muted-foreground">{{ t('space.ade.orchestrator.badge.label') }}</dt>
        <dd class="m-0"><AdeOrchestratorState :task="task.task" /></dd>
      </template>
      <template v-if="task.repos.length">
        <dt class="text-muted-foreground">{{ t('common.module.repositories.label') }}</dt>
        <dd class="m-0">{{ task.repos.join(', ') }}</dd>
      </template>
    </KeyValueList>
  </div>
</template>
