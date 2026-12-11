<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import { computed } from 'vue';
import EnvironmentPicker from './EnvironmentPicker.vue';
import { useEnvironmentsStore } from './store';

// The active environment in the status bar of every module; a click opens the picker above it.
const store = useEnvironmentsStore();
const activeName = computed(() =>
  t('workbench.environments.active.aria', {
    name: store.active?.name ?? t('common.field.noEnvironment.option'),
  }),
);
</script>

<template>
  <EnvironmentPicker mode="active" side="top">
    <template #trigger="{ label, value }">
      <StatusBarItem
        :icon="ICON.environments"
        :label="activeName"
        data-testid="status-environment"
        :data-value="value"
      >
        <span v-if="value !== ''" class="max-w-40 truncate">{{ label }}</span>
        <template #tip>
          <TooltipDetails
            :title="activeName"
            :hint="t('workbench.environments.statusItem.tooltip')"
          />
        </template>
      </StatusBarItem>
    </template>
  </EnvironmentPicker>
</template>
