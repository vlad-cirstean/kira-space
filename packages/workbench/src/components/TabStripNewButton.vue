<script setup lang="ts">
import type { ShortcutId } from '@shared/domain/shortcuts';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';

// `click` emits the button element so a caller can anchor a dropdown on its rect.
defineProps<{
  label: string;
  tooltip: string;
  hasPopup?: boolean;
  disabled?: boolean;
  shortcut?: ShortcutId;
}>();

const emit = defineEmits<{ click: [button: HTMLButtonElement] }>();

function onClick(e: MouseEvent): void {
  emit('click', e.currentTarget as HTMLButtonElement);
}
</script>

<template>
  <div class="h-full flex items-center shrink-0 pr-1 pl-0.5" data-testid="tab-strip-actions">
    <TooltipIconButton
      icon="add"
      :label="tooltip"
      :aria-label="label"
      size="title"
      :shortcut="shortcut"
      :disabled="disabled"
      :disabled-trigger="disabled"
      :aria-haspopup="hasPopup ? 'menu' : undefined"
      data-testid="tab-strip-new"
      @click="onClick"
    />
  </div>
</template>
