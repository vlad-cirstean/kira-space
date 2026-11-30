<script setup lang="ts">
import { BAND, BAND_INTERACTIVE, bandStyle, type Hue } from '@theme/colour';

// Faint hue ground behind a head: sets `--band` / `--band-hover` for it and its children. `hue` null
// is a plain wrapper (the parent chrome shows). `banded` tells the slot which of the two it got.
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
