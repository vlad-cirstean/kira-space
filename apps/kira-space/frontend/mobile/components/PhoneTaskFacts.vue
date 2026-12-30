<script setup lang="ts">
import { coverageText, denialText } from '@ade/board/sandboxChip';
import KeyValueList from '@theme/components/KeyValueList.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed } from 'vue';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import type { PhoneTask } from '../state/usePhoneBoard';

// Status, schedule, estimate, workflow, parent and repos as a definition list. A standing sandbox
// denial shows under Sandbox, with Acknowledge for a writer.
const props = defineProps<{
  task: PhoneTask;
  parent: { id: string; title: string } | null;
}>();

const { permissions } = storeToRefs(useAuthStore());
const writes = useAdeWrites();
const surface = useTaskAction();

function acknowledge(): void {
  void surface.run(() =>
    writes.ackSandboxDenial.mutateAsync({ taskId: props.task.task.id, key: newIntentKey() }),
  );
}

const schedule = computed(() => {
  if (props.task.shelf === 'later') return t('common.later.label');
  if (props.task.shelf === 'backlog') return t('space.common.backlog.label');
  return [props.task.bandLabel, props.task.meta].filter(Boolean).join(' · ');
});
</script>

<template>
  <div class="px-3 py-3">
    <KeyValueList data-testid="task-facts">
      <dt class="text-muted-foreground">{{ t('common.field.step.label') }}</dt>
      <dd class="m-0" data-testid="task-fact-step">
        {{ task.line.step || t('common.state.none.option')
        }}<span
          v-if="task.line.waitingOn"
          class="block text-kira-sm text-subtle"
          data-testid="task-fact-waiting-on"
          >{{
            task.line.waitingOn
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
      <template v-if="task.sandbox">
        <dt class="text-muted-foreground">{{ t('space.ade.taskLaunch.sandbox.label') }}</dt>
        <dd class="m-0 flex flex-col gap-1" data-testid="task-fact-sandbox">
          <span v-for="row in task.sandbox.rows" :key="row.label" class="flex flex-col">
            <span><span class="text-muted-foreground">{{ row.label }}</span> {{ row.value }}</span>
            <span v-if="row.coverage" class="text-kira-sm text-subtle">{{
              coverageText(row.coverage)
            }}</span>
          </span>
          <span class="text-kira-sm text-subtle" data-testid="task-fact-sandbox-exec">{{
            t('space.ade.sandbox.execNote.body')
          }}</span>
          <template v-if="task.task.sandboxDenial">
            <Alert variant="warn" data-testid="task-sandbox-denial">
              <AlertDescription>{{ denialText(task.task.sandboxDenial) }}</AlertDescription>
            </Alert>
            <Button
              v-if="permissions.write"
              size="touch"
              variant="dialog-primary"
              class="self-start"
              :pending="surface.pending.value"
              data-testid="task-sandbox-ack"
              @click="acknowledge"
            >
              {{ t('space.ade.needs.action.acknowledge.label') }}
            </Button>
            <Alert v-if="surface.error.value" variant="error" strip data-testid="needs-error">
              <AlertDescription>{{ surface.error.value }}</AlertDescription>
            </Alert>
          </template>
        </dd>
      </template>
      <template v-if="parent">
        <dt class="text-muted-foreground">{{ t('mobile.task.facts.parent.label') }}</dt>
        <dd class="m-0">
          <Button
            as-child
            variant="link"
            size="inline"
            class="justify-start whitespace-normal text-left"
          >
            <RouterLink
              :to="{ name: 'task', params: { taskId: parent.id } }"
              data-testid="task-parent"
              >{{
                parent.title
              }}</RouterLink
            >
          </Button>
        </dd>
      </template>
      <template v-if="task.repos.length">
        <dt class="text-muted-foreground">{{ t('common.module.repositories.label') }}</dt>
        <dd class="m-0">{{ task.repos.join(', ') }}</dd>
      </template>
    </KeyValueList>
  </div>
</template>
