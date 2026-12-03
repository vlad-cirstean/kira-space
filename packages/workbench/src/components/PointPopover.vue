<script setup lang="ts">
import { Popover, PopoverAnchor, PopoverContent } from '@theme/components/ui/popover';
import type { HTMLAttributes } from 'vue';

// Popover anchored to a viewport point (a click in a canvas or grid; the trigger is gone next
// frame). reka owns placement; the zero-size span is ContextMenu's virtual-point trick.
defineProps<{
  x: number;
  y: number;
  flush?: boolean;
  class?: HTMLAttributes['class'];
}>();
const open = defineModel<boolean>('open', { default: true });
</script>

<template>
  <Popover v-model:open="open">
    <PopoverAnchor as-child>
      <span class="fixed size-0" aria-hidden="true" :style="{ left: `${x}px`, top: `${y}px` }" />
    </PopoverAnchor>
    <PopoverContent
      align="start"
      :side-offset="6"
      avoid-collisions
      :flush="flush"
      :class="$props.class"
    >
      <slot />
    </PopoverContent>
  </Popover>
</template>
