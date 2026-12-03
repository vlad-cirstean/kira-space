<script setup lang="ts">
import { BAND, BAND_INTERACTIVE, bandStyle, type Hue } from '@theme/colour';

// Faint hue ground behind a head: sets `--band` / `--band-hover`; null `hue` is a plain wrapper.
// `banded` tells the slot which it got.
const props = defineProps<{ hue: Hue | null; interactive?: boolean }>();
</script>

<template>
  <div
    class="shrink-0"
    :class="hue ? (interactive ? BAND_INTERACTIVE : BAND) : undefined"
    :style="bandStyle(props.hue)"
  >
    <slot :banded="hue !== null" />
  </div>
</template>
