<script setup lang="ts">
import { STATUS_CHIP_CLASS } from '@theme/colour';
import { Badge } from '@theme/components/ui/badge';
import type { Tone } from './board/actions';
import { TONE_TAG_CLASS } from './tones';
import type { StatusColor } from './wire';

// Chip: `tone` for derived state, `color` for a task status (wins over `tone`; fixed 84px tint).
// `wide` pads a tone chip to a fixed width so rows of chips align.
defineProps<{ label: string; tone?: Tone; color?: StatusColor; wide?: boolean }>();
</script>

<template>
  <Badge
    variant="chip"
    :class="[
      color ? STATUS_CHIP_CLASS[color] : TONE_TAG_CLASS[tone ?? 'grey'],
      wide ? 'min-w-21 justify-center' : '',
    ]"
    :data-tone="color ? undefined : (tone ?? 'grey')"
    :data-color="color"
    data-testid="ade-chip"
    >{{
      label
    }}</Badge
  >
</template>
