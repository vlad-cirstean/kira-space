<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { cn } from '@theme/lib/utils';

// Panel/picker/list section heading. Default slot: right-aligned trailing actions. `data` marks a
// data-valued label as font-data; `collapsible` adds a chevron toggle; `count` trails the label.
defineProps<{
  label: string;
  collapsible?: boolean;
  expanded?: boolean;
  count?: number | string;
  flush?: boolean;
  data?: boolean;
}>();
const emit = defineEmits<(e: 'toggle') => void>();
</script>

<template>
  <button
    v-if="collapsible"
    type="button"
    data-slot="section-heading"
    :class="
      cn(
        'flex w-full items-center justify-between h-control-sm text-kira-sm text-subtle uppercase tracking-wider cursor-default',
        flush ? 'px-0' : 'px-1.5',
      )
    "
    :aria-expanded="expanded ?? false"
    @click="emit('toggle')"
  >
    <span class="flex min-w-0 items-center gap-1">
      <CodiconIcon :name="expanded ? 'chevron-down' : 'chevron-right'" :size="12" />
      <span :class="data && 'font-data normal-case tracking-normal'">{{ label }}</span>
    </span>
    <span v-if="count !== undefined" class="text-kira-sm tabular-nums">{{ count }}</span>
    <span v-if="$slots.default" class="ml-auto flex items-center gap-1 normal-case tracking-normal">
      <slot />
    </span>
  </button>
  <div
    v-else
    data-slot="section-heading"
    :class="
      cn(
        'flex items-center justify-between gap-1.5 h-control-sm text-kira-sm text-subtle uppercase tracking-wider',
        flush ? 'px-0' : 'px-1.5',
      )
    "
  >
    <span class="flex min-w-0 items-center gap-1.5">
      <slot name="leading" />
      <span :class="cn('min-w-0 truncate', data && 'font-data normal-case tracking-normal')">{{
        label
      }}</span>
    </span>
    <span v-if="count !== undefined" class="text-kira-sm tabular-nums">{{ count }}</span>
    <span v-if="$slots.default" class="ml-auto flex items-center gap-1 normal-case tracking-normal">
      <slot />
    </span>
  </div>
</template>
