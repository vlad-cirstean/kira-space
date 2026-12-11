<script setup lang="ts">
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { FieldDescription } from '@theme/components/ui/field';
import { NativeSelect } from '@theme/components/ui/native-select';
import { Textarea } from '@theme/components/ui/textarea';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import ConfirmDialogView from '@workbench/components/ConfirmDialogView.vue';
import { storeToRefs } from 'pinia';
import { computed, ref, watch } from 'vue';
import { useAuthStore } from '../state/auth';
import { newIntentKey, useAdeWrites } from '../state/useAdeWrites';
import type { PhoneTask } from '../state/usePhoneBoard';
import { useTaskActions } from '../state/useTaskActions';
import PermissionHint from './PermissionHint.vue';

// What fits a phone: move a step, start it, set a status, shelve the task. Title, estimate,
// workflow and planning a day stay on the computer.
const props = defineProps<{ task: PhoneTask; statuses: readonly { id: string; name: string }[] }>();

const { permissions } = storeToRefs(useAuthStore());
const actions = useTaskActions(() => props.task);
const writes = useAdeWrites();
const surface = useTaskAction();

const canMove = computed(() => props.task.blocks.length > 0);
const stopFirst = computed(() => props.task.moves.live);
// A review item stays on the Plan; a shelved task cannot go to its own shelf.
const shelves = computed(() =>
  props.task.task.kind === 'review'
    ? []
    : (['later', 'backlog'] as const).filter((s) => s !== props.task.shelf),
);

// The select shows the pick at once and falls back to the task's status when the write fails: the
// refetch returns the same id, so the prop alone would not move it back.
const shownStatus = ref(props.task.status.id);
watch(
  () => props.task.status.id,
  (id) => {
    shownStatus.value = id;
  },
);

async function setStatus(statusId: string): Promise<void> {
  if (statusId === props.task.status.id) return;
  shownStatus.value = statusId;
  const ok = await surface.run(() =>
    writes.setTaskStatus.mutateAsync({ taskId: props.task.task.id, statusId, key: newIntentKey() }),
  );
  if (!ok) shownStatus.value = props.task.status.id;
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
    <div v-if="canMove" class="flex flex-wrap gap-2" data-testid="plan-actions">
      <Button
        size="touch"
        variant="dialog"
        :disabled="stopFirst || !task.moves.prev"
        data-testid="plan-step-back"
        @click="actions.ask('back')"
      >
        {{ t('common.action.back.label') }}
      </Button>
      <Button
        size="touch"
        variant="dialog"
        :disabled="stopFirst || !task.moves.next"
        data-testid="plan-step-next"
        @click="actions.ask('next')"
      >
        {{ t('common.action.next.label') }}
      </Button>
      <Button
        v-if="actions.startKind.value"
        size="touch"
        variant="dialog-primary"
        data-testid="plan-start"
        @click="actions.ask('start')"
      >
        {{ t('common.action.start.label') }}
      </Button>
      <FieldDescription v-if="stopFirst" class="w-full">{{
        t('mobile.plan.stopFirst.hint')
      }}</FieldDescription>
    </div>

    <div class="flex items-center gap-2 text-kira-md">
      <span class="text-muted-foreground">{{ t('common.field.status.label') }}</span>
      <NativeSelect
        variant="bordered"
        class="min-h-touch flex-1"
        :aria-label="t('mobile.task.status.aria')"
        :model-value="shownStatus"
        data-testid="task-status-select"
        @update:model-value="(v) => void setStatus(String(v))"
      >
        <option v-for="s in statuses" :key="s.id" :value="s.id">{{ s.name }}</option>
      </NativeSelect>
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

  <ConfirmDialogView
    touch
    tone="primary"
    :open="actions.intent.value !== null"
    :title="actions.dialog.value.title"
    :message="actions.dialog.value.text"
    :confirm-label="actions.dialog.value.confirmLabel"
    :pending="actions.busy.value"
    :error="actions.error.value"
    :testids="{
      root: 'confirm-dialog',
      close: 'confirm-close',
      confirm: 'confirm-yes',
      error: 'confirm-error',
    }"
    @cancel="actions.cancel"
    @confirm="actions.confirm"
  >
    <Textarea
      v-if="
        permissions.agentInput &&
        (actions.intent.value === 'back' || actions.intent.value === 'next')
      "
      v-model="actions.notes.value"
      :placeholder="t('mobile.plan.notes.label')"
      :aria-label="t('mobile.plan.notes.label')"
      data-testid="plan-step-notes"
    />
  </ConfirmDialogView>
</template>
