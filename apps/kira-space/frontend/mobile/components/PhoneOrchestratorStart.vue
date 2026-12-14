<script setup lang="ts">
import { orchestratorStartable } from '@ade/board/taskLaunch';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { useRouter } from 'vue-router';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import type { PhoneTask } from '../state/usePhoneBoard';
import PermissionHint from './PermissionHint.vue';

// Start for a task whose orchestrator never ran or is down; the terminal opens on the computer and
// here.
const props = defineProps<{ task: PhoneTask }>();

const router = useRouter();
const { permissions } = storeToRefs(useAuthStore());
const writes = useAdeWrites();
const surface = useTaskAction();

async function start(): Promise<void> {
  let sessionId = '';
  const ok = await surface.run(async () => {
    sessionId = (
      await writes.startTask.mutateAsync({ taskId: props.task.task.id, key: newIntentKey() })
    ).sessionId;
  });
  if (ok) await router.push({ name: 'terminal', params: { sessionId } });
}
</script>

<template>
  <template v-if="orchestratorStartable(task.task)">
    <PermissionHint
      v-if="!permissions.agentInput"
      :what="t('mobile.task.start.agentInputOff.hint')"
    />
    <div v-else class="flex flex-col gap-2 px-3 py-3" data-testid="task-orchestrator-start-bar">
      <Button
        size="touch"
        variant="dialog"
        class="self-start"
        data-testid="task-orchestrator-start"
        @click="start"
        ><CodiconIcon name="play" :size="16" />{{ t('common.action.start.label') }}</Button
      >
      <Alert v-if="surface.error.value" variant="error" strip data-testid="task-start-error">
        <AlertDescription>{{ surface.error.value }}</AlertDescription>
      </Alert>
    </div>
  </template>
</template>
