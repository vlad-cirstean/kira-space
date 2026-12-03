<script setup lang="ts">
// Bar chrome and `--wails-draggable: drag` region (drag.ts). `#settings` teleports to body, out of
// the bar's stacking context.
import { cn } from '@theme/lib/utils';

defineProps<{ class?: string }>();
</script>

<template>
  <!-- wails-drag moves the window by dragging the bar; inert on Linux dev builds and under
       tests/ui. -->
  <div
    :class="
      cn(
        'relative flex items-center shrink-0 wails-drag h-titlebar min-h-titlebar pl-titlebar-inset pr-1.5 bg-chrome',
        $props.class,
      )
    "
  >
    <slot />
  </div>
  <Teleport to="body">
    <slot name="settings" />
  </Teleport>
</template>
