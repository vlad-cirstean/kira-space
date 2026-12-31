<script setup lang="ts">
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import type { HTMLAttributes } from 'vue';

// The ruled row of a phone list: stacked lines, or one line with `inline`.
const props = withDefaults(
  defineProps<{ as?: 'li' | 'div'; inline?: boolean; class?: HTMLAttributes['class'] }>(),
  { as: 'li', class: undefined },
);
</script>

<template>
  <component
    :is="as"
    :class="
      cn(
        rowVariants({ layout: 'ruled' }),
        'flex',
        inline ? 'items-center gap-2 text-kira-md' : 'flex-col gap-1',
        props.class,
      )
    "
  >
    <slot />
  </component>
</template>
