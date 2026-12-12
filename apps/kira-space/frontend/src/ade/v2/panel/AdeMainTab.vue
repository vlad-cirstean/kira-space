<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Field, FieldLabel } from '@theme/components/ui/field';
import { Switch } from '@theme/components/ui/switch';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { useKeptScroll } from '@workbench/behaviour/viewState';
import { computed, useTemplateRef } from 'vue';
import AdeParentChip from '../AdeParentChip.vue';
import { statusWhy, taskPatch } from '../board/panelFacts';
import AdeTaskSteps from '../details/AdeTaskSteps.vue';
import AdeTaskChildren from '../plan/AdeTaskChildren.vue';
import type { CardModel } from '../plan/usePlanModel';
import { useUpdateTask } from '../queries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import type { TaskPatch } from '../wire';
import AdeEstimateField from './AdeEstimateField.vue';
import AdeMainBranches from './AdeMainBranches.vue';
import AdeStatusPicker from './AdeStatusPicker.vue';
import AdeWorkflowBlock from './AdeWorkflowBlock.vue';
import { useEstimateWrite } from './useEstimateWrite';

// Main tab: the step rail, the editable fields, the children, the branches, then the workflow.
const props = defineProps<{ card: CardModel }>();

const update = useUpdateTask();
const boardUi = useAdeBoardUiStore();

const task = computed(() => props.card.task);
const review = computed(() => props.card.review);
const surface = useTaskAction();
const fieldError = surface.error;
const est = useEstimateWrite(() => task.value.id);

async function write(patch: Partial<TaskPatch>): Promise<boolean> {
  return surface.run(() => update.mutateAsync({ taskId: task.value.id, patch: taskPatch(patch) }));
}

const why = computed(() => statusWhy(task.value, props.card.blocked, props.card.progress));

const spanDays = computed(() => props.card.entry.span);

const bodyEl = useTemplateRef<HTMLElement>('bodyEl');
useKeptScroll(() => `ade:task:${props.card.task.id}:main`, bodyEl);
</script>

<template>
  <div
    ref="bodyEl"
    class="flex min-h-0 flex-1 flex-col gap-3 overflow-auto px-1.5 py-3 text-kira-md"
    data-testid="ade-main-tab"
  >
    <AdeTaskSteps :task-id="task.id" class="px-1.5" />

    <div class="@container flex flex-col gap-2 px-1.5" data-testid="ade-main-fields">
      <Field orientation="responsive">
        <FieldLabel>{{ t('common.field.status.label') }}</FieldLabel>
        <div class="flex min-w-0 items-center gap-1.5">
          <AdeStatusPicker :card="card" />
          <Badge v-if="card.blocked" variant="error" data-testid="ade-task-blocked">{{
            t('space.common.status.blocked.status')
          }}</Badge>
          <span class="truncate" :class="rowMeta" data-testid="ade-task-status-why">{{ why }}</span>
        </div>
      </Field>
      <Field orientation="responsive">
        <FieldLabel for="ade-est-num">{{ t('space.ade.estimate.field.label') }}</FieldLabel>
        <div class="flex min-w-0 items-center gap-1.5">
          <AdeEstimateField
            :est="task.est"
            :days="spanDays"
            :error="est.error.value"
            @save="est.save"
          />
        </div>
      </Field>
      <Field v-if="card.parent" orientation="responsive" data-testid="ade-task-parent-row">
        <FieldLabel>{{ t('space.ade.orchestrator.parent.label') }}</FieldLabel>
        <div class="flex min-w-0 items-center gap-1.5">
          <AdeParentChip
            :parent="card.parent"
            @select="card.parent && boardUi.select(card.parent.id)"
          />
        </div>
      </Field>
      <Field v-if="!review" orientation="responsive">
        <FieldLabel for="ade-task-parked">{{ t('space.ade.board.notMerging.label') }}</FieldLabel>
        <div class="flex min-w-0 items-center gap-1.5">
          <Switch
            id="ade-task-parked"
            :model-value="card.parked"
            data-testid="ade-task-parked"
            @update:model-value="(v: boolean) => write({ kind: v ? 'parked' : 'task' })"
          />
          <span class="truncate" :class="rowMeta">{{
            t('space.ade.taskTab.notMerging.hint')
          }}</span>
        </div>
      </Field>
      <Alert v-if="fieldError" variant="error" data-testid="ade-task-error"
        ><AlertDescription>{{ fieldError }}</AlertDescription></Alert
      >
    </div>

    <div v-if="card.orchestrator" class="flex flex-col gap-1 px-1.5">
      <SectionHeading flush :label="t('space.ade.orchestrator.children.label')" />
      <AdeTaskChildren :card="card" testid="ade-main-children" />
    </div>

    <AdeMainBranches :card="card" @error="surface.fail" />

    <AdeWorkflowBlock v-if="!review && !card.parked" :card="card" />
  </div>
</template>
