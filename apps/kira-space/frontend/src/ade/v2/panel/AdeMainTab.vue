<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Field, FieldError, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { useInlineEdit } from '@workbench/behaviour/inlineEdit';
import { useKeptScroll } from '@workbench/behaviour/viewState';
import { computed, useTemplateRef } from 'vue';
import AdeParentChip from '../AdeParentChip.vue';
import { taskPatch } from '../board/panelFacts';
import { AdeWaitingOnMax } from '../board/stepLine';
import AdeTaskSteps from '../details/AdeTaskSteps.vue';
import AdeLinkStrip from '../links/AdeLinkStrip.vue';
import AdeTaskChildren from '../plan/AdeTaskChildren.vue';
import type { CardModel } from '../plan/usePlanModel';
import { useUpdateTask } from '../queries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import AdeEstimateField from './AdeEstimateField.vue';
import AdeMainAgents from './AdeMainAgents.vue';
import AdeMainBranches from './AdeMainBranches.vue';
import { useEstimateWrite } from './useEstimateWrite';

// Main tab: the step rail, the editable fields, the agents with their last reply, the branches,
// then the links.
const props = defineProps<{ card: CardModel }>();
const emit = defineEmits<{ openSession: [sessionId: string] }>();

const boardUi = useAdeBoardUiStore();

const task = computed(() => props.card.task);
const surface = useTaskAction();
const fieldError = surface.error;
const est = useEstimateWrite(() => task.value.id);

const spanDays = computed(() => props.card.entry.span);

const update = useUpdateTask();
const waitingEdit = useInlineEdit({
  source: () => task.value.waitingOn,
  commit: async (waitingOn) => {
    await update.mutateAsync({ taskId: task.value.id, patch: taskPatch({ waitingOn }) });
  },
  allowEmpty: true,
});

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
        <FieldLabel>{{ t('common.field.step.label') }}</FieldLabel>
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="min-w-0 truncate text-fg" data-testid="ade-main-step">{{
            task.step || t('common.state.none.option')
          }}</span>
        </div>
      </Field>
      <Field orientation="responsive">
        <FieldLabel for="ade-waiting-on">{{ t('space.ade.waitingOn.label') }}</FieldLabel>
        <div class="flex min-w-0 flex-col gap-1">
          <Input
            id="ade-waiting-on"
            :model-value="waitingEdit.text.value"
            :maxlength="AdeWaitingOnMax"
            appearance="inline"
            size="fluid"
            class="min-w-0 text-ellipsis"
            data-testid="ade-waiting-on-input"
            @update:model-value="waitingEdit.onInput"
            @blur="waitingEdit.onCommit"
            @keydown="waitingEdit.onKeydown"
          />
          <FieldError v-if="waitingEdit.error.value" data-testid="ade-waiting-on-error">{{
            waitingEdit.error.value
          }}</FieldError>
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
      <Alert v-if="fieldError" variant="error" data-testid="ade-task-error"
        ><AlertDescription>{{ fieldError }}</AlertDescription></Alert
      >
    </div>

    <div v-if="card.orchestrator" class="flex flex-col gap-1 px-1.5">
      <SectionHeading flush :label="t('space.ade.orchestrator.children.label')" />
      <AdeTaskChildren :card="card" testid="ade-main-children" />
    </div>

    <AdeMainAgents :task-id="task.id" class="px-1.5" />

    <AdeMainBranches :card="card" @error="surface.fail" />

    <AdeLinkStrip
      :task="task"
      mode="edit"
      class="px-1.5"
      @open-session="emit('openSession', $event)"
    />
  </div>
</template>
