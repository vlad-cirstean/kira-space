<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { Button } from '@theme/components/ui/button';
import { cn } from '@theme/lib/utils';

// Section heading: default slot is right-aligned actions; `data` sets font-data, `collapsible` adds
// a chevron, `count` trails the label.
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
  <Button
    v-if="collapsible"
    type="button"
    variant="toolbar"
    size="status"
    data-slot="section-heading"
    :class="
      cn(
        'flex w-full justify-between font-normal text-subtle uppercase tracking-wider aria-expanded:bg-transparent aria-expanded:text-subtle',
        flush && 'px-0',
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
  </Button>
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
