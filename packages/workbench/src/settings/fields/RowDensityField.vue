<script setup lang="ts">
import type { AppearanceSettings, RowDensity } from '@shared/domain/settings';
import ResetToDefaultButton from '@theme/components/ResetToDefaultButton.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import { Field, FieldLabel } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { computed } from 'vue';

// The row-density button pair (compact/comfortable); the helper text and the Studio preview table
// stay app-side through the default slot.
const props = defineProps<{
  appearance: AppearanceSettings;
  isAtDefault: (section: 'appearance', key: 'rowDensity') => boolean;
  resetLeaf: (section: 'appearance', key: 'rowDensity') => void;
}>();

const DENSITY_ITEMS = computed(() => [
  {
    value: 'compact',
    label: t('workbench.settings.rowCompact.option'),
    testid: 'settings-appearance-rowDensity-compact',
  },
  {
    value: 'comfortable',
    label: t('workbench.settings.rowComfortable.option'),
    testid: 'settings-appearance-rowDensity-comfortable',
  },
]);

function setRowDensity(density: RowDensity): void {
  props.appearance.rowDensity = density;
}
</script>

<template>
  <Field>
    <div class="flex items-center justify-between gap-1">
      <FieldLabel>{{ t('workbench.settings.rowHeight.label') }}</FieldLabel>
      <ResetToDefaultButton
        data-testid="settings-reset-appearance-rowDensity"
        :at-default="isAtDefault('appearance', 'rowDensity')"
        @click="resetLeaf('appearance', 'rowDensity')"
      />
    </div>
    <SecondaryTabs
      variant="choice"
      size="kira-lg"
      :aria-label="t('workbench.settings.rowHeight.label')"
      :model-value="appearance.rowDensity"
      :items="DENSITY_ITEMS"
      @update:model-value="(v) => setRowDensity(v as RowDensity)"
    />
    <slot />
  </Field>
</template>
