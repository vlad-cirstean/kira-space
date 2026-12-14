<script setup lang="ts">
import { Button } from '@theme/components/ui/button';
import { Field, FieldError, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { computed, ref, watch } from 'vue';
import AdeTaskStatus from '../AdeTaskStatus.vue';
import { statusChipLabel } from '../board/needsYou';
import { taskPatch } from '../board/panelFacts';
import { AdeStatusMax, AdeWaitingOnMax } from '../board/status';
import { useUpdateTask } from '../queries';
import type { CardModel } from './usePlanModel';

// Free-text status and what the task waits on; a save appends a user `status.set` event. `plain`
// shows the status text alone, with no wait.
const props = defineProps<{ card: CardModel; plain?: boolean }>();

// The accessible name is the visible chip label, so a wait is announced too.
const chipLabel = computed(() =>
  statusChipLabel(props.card.status.text, props.plain ? [] : props.card.waits),
);

const update = useUpdateTask();
const open = ref(false);
const status = ref('');
const waitingOn = ref('');

watch(
  open,
  (o) => {
    if (!o) return;
    status.value = props.card.task.status;
    waitingOn.value = props.card.task.waitingOn;
  },
  { immediate: true },
);

async function save(): Promise<void> {
  const text = status.value.trim();
  if (!text) return;
  try {
    await update.mutateAsync({
      taskId: props.card.task.id,
      patch: taskPatch({ status: text, waitingOn: waitingOn.value.trim() }),
    });
    open.value = false;
  } catch {
    // The mutation's error state shows below.
  }
}
</script>

<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child>
      <Button
        type="button"
        variant="toolbar"
        size="inline"
        class="max-w-full min-w-0 justify-start gap-1.5 truncate"
        :aria-label="t('space.ade.plan.card.status.aria', { value: chipLabel })"
        data-testid="ade-row-status"
        @click.stop
      >
        <AdeTaskStatus :status="card.status" :waits="plain ? [] : card.waits" />
      </Button>
    </PopoverTrigger>
    <PopoverContent align="start" class="w-auto" @click.stop>
      <form class="flex w-56 flex-col gap-2" @submit.prevent="save">
        <Field>
          <FieldLabel :for="`ade-status-${card.task.id}`">{{
            t('common.field.status.label')
          }}</FieldLabel>
          <Input
            :id="`ade-status-${card.task.id}`"
            v-model="status"
            :maxlength="AdeStatusMax"
            data-testid="ade-status-input"
          />
        </Field>
        <Field>
          <FieldLabel :for="`ade-waiting-${card.task.id}`">{{
            t('space.ade.status.waitingOn.label')
          }}</FieldLabel>
          <Input
            :id="`ade-waiting-${card.task.id}`"
            v-model="waitingOn"
            :maxlength="AdeWaitingOnMax"
            data-testid="ade-waiting-on-input"
          />
        </Field>
        <FieldError v-if="update.error.value" data-testid="ade-status-edit-error">{{
          String(update.error.value)
        }}</FieldError>
        <Button
          type="submit"
          variant="dialog-primary"
          size="kira"
          :disabled="!status.trim()"
          data-testid="ade-status-save"
          >{{
            t('common.action.save.label')
          }}</Button
        >
      </form>
    </PopoverContent>
  </Popover>
</template>
