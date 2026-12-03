<script setup lang="ts">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { KeepAwakeStatus } from '../bridge/wireTypes';

// Keep-awake toggle and "New window" button. Render and emit only; click logic stays app-side (a
// package cannot import the app's store or control).
const props = defineProps<{ keepAwake: KeepAwakeStatus }>();
const emit = defineEmits<{ toggleKeepAwake: []; newWindow: [] }>();

// aria-pressed plus this tooltip name the state; @vscode/codicons has no coffee-off glyph to swap
// to.
const keepAwakeTooltip = computed(() => {
  if (props.keepAwake.error)
    return t('workbench.titleBar.keepAwakeFailed.error', { error: props.keepAwake.error });
  return props.keepAwake.manual
    ? t('workbench.titleBar.allowSleep.tooltip')
    : t('workbench.titleBar.keepAwake.tooltip');
});
</script>

<template>
  <TooltipIconButton
    v-if="keepAwake.supported"
    icon="coffee"
    :label="keepAwakeTooltip"
    :aria-label="t('workbench.titleBar.keepAwake.tooltip')"
    :icon-size="16"
    variant="title"
    size="title"
    :aria-pressed="keepAwake.manual"
    data-testid="toggle-keep-awake"
    @click="emit('toggleKeepAwake')"
  />
  <TooltipIconButton
    icon="empty-window"
    :label="t('workbench.titleBar.newWindow.label')"
    shortcut="window.new"
    :icon-size="16"
    variant="title"
    size="title"
    data-testid="new-window"
    @click="emit('newWindow')"
  />
</template>
