<script setup lang="ts">
import { computed } from 'vue';

// P263 §2.2: one 8px status dot. `colorClass` is a literal background class from a class map in
// colour.ts (e.g. STATUS_DOT_CLASS for a task status) and wins over `tone`; `pulse` marks a transitional
// state; `label` exposes it to assistive tech.
const props = withDefaults(
  defineProps<{
    tone?: 'ok' | 'warn' | 'error' | 'info' | 'muted' | 'state-on';
    colorClass?: string;
    pulse?: boolean;
    label?: string;
  }>(),
  { tone: 'muted', colorClass: undefined, pulse: false, label: undefined },
);

const TONE_CLASS = {
  ok: 'bg-ok',
  warn: 'bg-warn',
  error: 'bg-error',
  info: 'bg-info',
  muted: 'bg-subtle',
  'state-on': 'bg-state-on',
} as const;

const toneClass = computed(() => props.colorClass ?? TONE_CLASS[props.tone]);
</script>

<template>
  <span
    data-slot="status-dot"
    class="inline-block size-2 shrink-0 rounded-full"
    :class="[toneClass, pulse && 'animate-pulse']"
    :role="label ? 'img' : undefined"
    :aria-label="label"
  />
</template>
