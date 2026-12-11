<script setup lang="ts">
import type { ScriptRunAde, ScriptRunPreview } from '@shared/domain/scriptRuns';
import { Field, FieldLabel } from '@theme/components/ui/field';
import VarText from '@theme/components/VarText.vue';
import { t } from '@theme/i18n';
import CatalogText from '@theme/i18n/CatalogText.vue';
import { computed, useId } from 'vue';
import BranchPicker from '../../components/pickers/BranchPicker.vue';
import PickerPopover from '../../components/pickers/PickerPopover.vue';
import type { PickerOption } from '../../lib/pickerOptions';

const props = defineProps<{ needs: ScriptRunPreview['needs']; ade: ScriptRunAde | null }>();
const taskId = defineModel<string>('taskId', { required: true });
const branchId = defineModel<string>('branchId', { required: true });
const idBase = useId();

const taskTitle = computed(
  () =>
    props.needs.tasks.find((task) => task.id === taskId.value)?.title ?? props.ade?.taskTitle ?? '',
);

const tasks = computed<PickerOption[]>(() =>
  props.needs.tasks.map((task) => ({ value: task.id, label: task.title })),
);

const branches = computed<PickerOption[]>(() =>
  props.needs.branches.map((b) => ({
    value: b.id,
    label: b.label,
    disabled: b.disabled,
    reason: b.disabled ? b.why : undefined,
  })),
);

function pickTask(id: string): void {
  if (id !== taskId.value) branchId.value = '';
  taskId.value = id;
}
</script>

<template>
  <div class="flex flex-col gap-3" data-testid="run-ade">
    <Field v-if="needs.tasks.length > 0">
      <FieldLabel :for="`${idBase}-task`" required>{{ t('common.task.label') }}</FieldLabel>
      <PickerPopover
        :id="`${idBase}-task`"
        :model-value="taskId || null"
        testid="run-task"
        :options="tasks"
        :placeholder="t('automations.run.chooseTask.placeholder')"
        :trigger-label="taskTitle || undefined"
        :search-placeholder="t('automations.run.findTask.placeholder')"
        :empty-text="t('automations.run.noTasks.empty')"
        recent-key="ade.task"
        @select="(o) => pickTask(o.value)"
      />
    </Field>

    <Field v-if="needs.branches.length > 0">
      <FieldLabel :for="`${idBase}-branch`" required>{{
        t('common.field.branch.label')
      }}</FieldLabel>
      <BranchPicker
        :id="`${idBase}-branch`"
        :model-value="branchId || null"
        testid="run-branch"
        recent-key="ade.branch"
        :branches="branches"
        :placeholder="t('common.action.choose.label')"
        @update:model-value="(v) => (branchId = v ?? '')"
      />
    </Field>

    <div v-if="ade" class="text-kira-sm text-muted-foreground" data-testid="run-ade-context">
      <CatalogText
        :k="
          ade.branchLabel ? 'automations.run.taskOnBranch.label' : 'automations.run.taskOnly.label'
        "
      >
        <template #task><VarText :parts="[{ name: 'task', value: ade.taskTitle }]" /></template>
        <template #branch
          ><VarText
            :parts="[{ name: 'branch', value: ade.branchLabel ?? '', kind: 'branch' }]"
          /></template
        >
      </CatalogText>
    </div>
  </div>
</template>
