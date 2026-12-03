<script setup lang="ts">
import { cn } from '@theme/lib/utils';
import type { HTMLAttributes } from 'vue';

// Toolbar recipe (h-bar shrink-0 flex items-center gap-1.5 px-2) carried once across views; `class`
// merges via cn().
const props = defineProps<{ class?: HTMLAttributes['class'] }>();
</script>

<template>
  <div :class="cn('h-bar shrink-0 flex items-center gap-1.5 px-2', props.class)">
    <slot />
  </div>
</template>
