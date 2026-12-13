<script setup lang="ts">
import { AdeStatusMax, AdeWaitingOnMax } from '@ade/board/status';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { storeToRefs } from 'pinia';
import { computed, ref, watch } from 'vue';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import type { PhoneTask } from '../state/usePhoneBoard';
import PermissionHint from './PermissionHint.vue';

// What fits a phone: set a status, mark done, shelve the task. Title, estimate and planning a day
// stay on the computer.
const props = defineProps<{ task: PhoneTask }>();

const { permissions } = storeToRefs(useAuthStore());
const writes = useAdeWrites();
const surface = useTaskAction();

// A review item stays on the Plan; a shelved task cannot go to its own shelf.
const shelves = computed(() =>
  props.task.task.kind === 'review'
    ? []
    : (['later', 'backlog'] as const).filter((s) => s !== props.task.shelf),
);

const statusText = ref(props.task.task.status);
const waitingText = ref(props.task.task.waitingOn);
watch(
  () => [props.task.task.status, props.task.task.waitingOn] as const,
  ([status, waitingOn]) => {
    statusText.value = status;
    waitingText.value = waitingOn;
  },
);

async function saveStatus(): Promise<void> {
  const status = statusText.value.trim();
  if (!status) return;
  await surface.run(() =>
    writes.setTaskStatus.mutateAsync({
      taskId: props.task.task.id,
      status,
      waitingOn: waitingText.value.trim(),
      key: newIntentKey(),
    }),
  );
}

function toggleDone(): void {
  void surface.run(() =>
    writes.setTaskDone.mutateAsync({
      taskId: props.task.task.id,
      done: !props.task.task.done,
      key: newIntentKey(),
    }),
  );
}

function shelve(shelf: 'later' | 'backlog'): void {
  void surface.run(() =>
    writes.shelveTask.mutateAsync({
      taskId: props.task.task.id,
      shelf,
      beforeId: '',
      key: newIntentKey(),
    }),
  );
}
</script>

<template>
  <PermissionHint v-if="!permissions.write" :what="t('mobile.task.actions.writeOff.hint')" />
  <div v-else class="flex flex-col gap-3 px-3 py-3" data-testid="task-actions">
    <form class="flex flex-col gap-2 text-kira-md" @submit.prevent="saveStatus">
      <Input
        v-model="statusText"
        class="min-h-touch"
        :maxlength="AdeStatusMax"
        :aria-label="t('mobile.task.status.aria')"
        data-testid="task-status-input"
      />
      <Input
        v-model="waitingText"
        class="min-h-touch"
        :maxlength="AdeWaitingOnMax"
        :aria-label="t('space.ade.status.waitingOn.label')"
        data-testid="task-waiting-on-input"
      />
      <Button
        type="submit"
        size="touch"
        variant="dialog"
        :disabled="!statusText.trim()"
        data-testid="task-status-save"
        >{{
          t('common.action.save.label')
        }}</Button
      >
    </form>

    <div v-if="task.task.kind !== 'review'" class="flex flex-wrap gap-2">
      <Button size="touch" variant="dialog" data-testid="task-done" @click="toggleDone">
        {{ task.task.done ? t('common.action.reopen.label') : t('common.action.markDone.label') }}
      </Button>
    </div>

    <div v-if="shelves.length" class="flex flex-wrap gap-2">
      <Button
        v-for="shelf in shelves"
        :key="shelf"
        size="touch"
        variant="dialog"
        :data-testid="`task-shelve-${shelf}`"
        @click="shelve(shelf)"
      >
        {{
          shelf === 'later'
            ? t('space.ade.board.taskMenu.moveLater.label')
            : t('space.ade.board.taskMenu.moveBacklog.label')
        }}
      </Button>
    </div>

    <Alert v-if="surface.error.value" variant="error" strip data-testid="task-write-error">
      <AlertDescription>{{ surface.error.value }}</AlertDescription>
    </Alert>
  </div>
</template>
