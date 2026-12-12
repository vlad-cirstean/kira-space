<script setup lang="ts">
import { Badge } from '@theme/components/ui/badge';
import type { Tone } from './board/actions';
import { TONE_TAG_CLASS } from './tones';

// Chip: `tone` for derived state; `wide` pads a tone chip to align rows.
defineProps<{ label: string; tone?: Tone; wide?: boolean }>();
</script>

<template>
  <Badge
    variant="chip"
    :class="[TONE_TAG_CLASS[tone ?? 'grey'], wide ? 'min-w-21 justify-center' : '']"
    :data-tone="tone ?? 'grey'"
    data-testid="ade-chip"
    >{{
      label
    }}</Badge
  >
</template>
