<script setup lang="ts">
import type { ShortcutId } from '@shared/domain/shortcuts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import ShortcutKbd from '@theme/components/ShortcutKbd.vue';
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from '@theme/components/ui/input-group';
import { t } from '@theme/i18n';
import { ariaKeyShortcuts } from '@theme/shortcutText';
import { useTemplateRef } from 'vue';

// The one search/filter box, attrs on the <input>. Esc clears a value; when empty it bubbles to
// close the surface.
defineOptions({ inheritAttrs: false });

const _props = withDefaults(
  defineProps<{
    placeholder?: string;
    ariaLabel?: string;
    size?: 'kira' | 'kira-lg';
    /** Registry chord that focuses this field, a chip while empty (a tooltip would pop open on
     * focus). */
    shortcut?: ShortcutId;
  }>(),
  {
    placeholder: () => t('common.action.search.label'),
    ariaLabel: undefined,
    size: 'kira',
    shortcut: undefined,
  },
);

const model = defineModel<string>({ required: true });

const input = useTemplateRef<{ $el: HTMLInputElement }>('input');

function focus(): void {
  input.value?.$el.focus();
}

function onEscape(e: KeyboardEvent): void {
  if (e.isComposing || e.defaultPrevented || model.value === '') return;
  e.stopPropagation();
  model.value = '';
}

function clear(): void {
  model.value = '';
  focus();
}

defineExpose({ focus });
</script>

<template>
  <InputGroup :variant="size" data-slot="search-field">
    <InputGroupAddon align="inline-start">
      <CodiconIcon name="search" :size="13" />
    </InputGroupAddon>
    <InputGroupInput
      ref="input"
      v-bind="$attrs"
      :model-value="model"
      :placeholder="placeholder"
      :aria-label="ariaLabel ?? placeholder"
      :aria-keyshortcuts="shortcut && ariaKeyShortcuts(shortcut)"
      :size="size"
      @update:model-value="model = String($event)"
      @keydown.escape="onEscape"
    />
    <InputGroupAddon v-if="shortcut && model === ''" align="inline-end">
      <ShortcutKbd :id="shortcut" />
    </InputGroupAddon>
    <InputGroupAddon v-if="model !== ''" align="inline-end">
      <InputGroupButton
        size="icon-xs"
        class="size-4"
        :aria-label="t('common.action.clearSearch.label')"
        @click="clear"
      >
        <CodiconIcon name="close" :size="12" />
      </InputGroupButton>
    </InputGroupAddon>
  </InputGroup>
</template>
