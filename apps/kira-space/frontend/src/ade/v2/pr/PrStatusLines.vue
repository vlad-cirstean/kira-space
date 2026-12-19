<script setup lang="ts">
import { t } from '@theme/i18n';
import { TONE_TEXT } from '@theme/lib/statusTone';
import type { PrGlyphModel } from './prGlyph';

// One element per line, never a joined string. `tinted` colours each by tone (inline); tooltips
// keep the body colour.
defineProps<{
  lines: PrGlyphModel['lines'];
  as?: 'div' | 'span';
  tinted?: boolean;
  linePrefix?: string;
}>();
</script>

<template>
  <component
    :is="as ?? 'span'"
    v-for="l in lines"
    :key="l.part"
    :class="tinted ? TONE_TEXT[l.tone] : undefined"
    :data-part="l.part"
    :data-mergeable="l.part === 'mergeable' ? l.value : undefined"
    :data-testid="linePrefix ? `${linePrefix}-${l.part}` : undefined"
    >{{
      t(l.label, l.vars)
    }}</component
  >
</template>
