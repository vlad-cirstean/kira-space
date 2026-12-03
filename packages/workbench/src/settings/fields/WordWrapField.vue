<script setup lang="ts">
import type { AppearanceSettings } from '@shared/domain/settings';
import ResetToDefaultButton from '@theme/components/ResetToDefaultButton.vue';
import { Field, FieldContent, FieldGroup, FieldLabel } from '@theme/components/ui/field';
import { Switch } from '@theme/components/ui/switch';
import { t } from '@theme/i18n';
import { useId } from 'vue';

// Word-wrap checkbox row shared by both apps' AppearancePane; helper text differs per app, so it
// stays app-side in the default slot.
const props = defineProps<{
  appearance: AppearanceSettings;
  isAtDefault: (section: 'appearance', key: 'wordWrap') => boolean;
  resetLeaf: (section: 'appearance', key: 'wordWrap') => void;
}>();

function onWordWrapChange(checked: boolean): void {
  props.appearance.wordWrap = checked;
}

// `for`/`id` keeps the label-wraps-control association (as in FontSizeField.vue) now that the
// wrapper is a plain <Field> div.
const wordWrapId = useId();
</script>

<template>
  <FieldGroup>
    <Field orientation="horizontal">
      <Switch
        :id="wordWrapId"
        :model-value="appearance.wordWrap"
        data-testid="settings-word-wrap"
        @update:model-value="(v) => onWordWrapChange(v === true)"
      />
      <FieldContent>
        <FieldLabel :for="wordWrapId">{{ t('workbench.settings.wordWrap.label') }}</FieldLabel>
        <slot />
      </FieldContent>
    </Field>
    <ResetToDefaultButton
      class="ml-auto"
      data-testid="settings-reset-appearance-wordWrap"
      :at-default="isAtDefault('appearance', 'wordWrap')"
      @click="resetLeaf('appearance', 'wordWrap')"
    />
  </FieldGroup>
</template>
