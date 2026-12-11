<script setup lang="ts">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { formatDateTime } from '@workbench/behaviour/format';
import PickerPopover from '@workbench/components/pickers/PickerPopover.vue';
import type { PickerOption } from '@workbench/lib/pickerOptions';
import { computed } from 'vue';
import { usePlanModel } from './usePlanModel';

// Picking only reports it; the parent selects, so the archived panel opens by the Plan.
const emit = defineEmits<{ pick: [taskId: string] }>();
const { history, repoLabel } = usePlanModel();

const options = computed<PickerOption[]>(() =>
  history.value.map((e) => ({
    value: e.taskId,
    label: e.title,
    subtitle: [
      e.jiraKey !== e.title ? e.jiraKey : '',
      e.codeRepoIds.map(repoLabel).join(' · '),
      formatDateTime(e.archivedAt),
      e.mergedAt ? t('common.merged.status') : '',
    ]
      .filter(Boolean)
      .join(' · '),
    keywords: e.jiraKey ? [e.jiraKey] : [],
  })),
);
</script>

<template>
  <PickerPopover
    v-if="history.length"
    :model-value="null"
    :options="options"
    :placeholder="t('space.ade.plan.history.find.label')"
    :search-placeholder="t('space.ade.plan.history.find.label')"
    :empty-text="t('common.state.noMatches.empty')"
    content-class="w-96"
    testid="ade-archived-find"
    @select="(o) => emit('pick', o.value)"
  >
    <template #trigger>
      <TooltipIconButton
        icon="search"
        :label="t('space.ade.plan.history.find.label')"
        data-testid="ade-archived-find"
      />
    </template>
  </PickerPopover>
</template>
