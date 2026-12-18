<script setup lang="ts">
import KeyValueList from '@theme/components/KeyValueList.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Button } from '@theme/components/ui/button';
import { FieldDescription } from '@theme/components/ui/field';
import { Popover, PopoverContent, PopoverTrigger } from '@theme/components/ui/popover';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import RelativeTime from '@workbench/components/RelativeTime.vue';
import { computed } from 'vue';
import { coverageText, denialText, sandboxChip } from '../board/sandboxChip';
import { usePlanModel } from '../plan/usePlanModel';
import { useAckSandboxDenial } from '../queries';
import type { Task } from '../wire';
import AdeSandboxBadge from './AdeSandboxBadge.vue';

// What the owner set for the task and whether this machine enforces it. A standing denial is
// acknowledged here.
const props = defineProps<{ task: Task }>();

const { boardQuery } = usePlanModel();
const ack = useAckSandboxDenial();
const surface = useTaskAction();

const model = computed(() =>
  sandboxChip(props.task.sandbox, boardQuery.data.value?.sandboxCoverage, props.task.sandboxDenial),
);
const denial = computed(() => props.task.sandboxDenial);

function acknowledge(): void {
  void surface.run(() => ack.mutateAsync({ taskId: props.task.id }));
}
</script>

<template>
  <Popover v-if="model">
    <PopoverTrigger as-child>
      <Button
        type="button"
        variant="toolbar"
        size="inline"
        class="max-w-full min-w-0"
        :aria-label="t('space.ade.sandbox.chip.aria', { value: model.label })"
        @click.stop
      >
        <AdeSandboxBadge :model="model" />
      </Button>
    </PopoverTrigger>
    <PopoverContent align="end" class="w-80" data-testid="ade-sandbox-popover" @click.stop>
      <div class="flex flex-col gap-2">
        <Alert v-if="denial" variant="warn" data-testid="ade-sandbox-denial">
          <AlertDescription>
            <span class="flex flex-col gap-1">
              <span>{{ denialText(denial) }}</span>
              <RelativeTime class="text-kira-sm" :at="denial.at" />
            </span>
          </AlertDescription>
        </Alert>
        <KeyValueList density="compact">
          <template v-for="row in model.rows" :key="row.label">
            <dt>{{ row.label }}</dt>
            <dd class="flex flex-col">
              <span>{{ row.value }}</span>
              <span v-if="row.coverage" class="text-muted-foreground">{{
                coverageText(row.coverage)
              }}</span>
            </dd>
          </template>
        </KeyValueList>
        <FieldDescription data-testid="ade-sandbox-exec-note">{{
          t('space.ade.sandbox.execNote.body')
        }}</FieldDescription>
        <FieldDescription>{{ t('space.ade.sandbox.restartHint.body') }}</FieldDescription>
        <Alert v-if="surface.error.value" variant="error" data-testid="ade-sandbox-ack-error">
          <AlertDescription>{{ surface.error.value }}</AlertDescription>
        </Alert>
        <Button
          v-if="denial"
          type="button"
          variant="dialog-primary"
          size="kira"
          :pending="surface.pending.value"
          data-testid="ade-sandbox-ack"
          @click="acknowledge"
          >{{
            t('space.ade.needs.action.acknowledge.label')
          }}</Button
        >
      </div>
    </PopoverContent>
  </Popover>
</template>
