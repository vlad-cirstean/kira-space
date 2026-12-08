<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { STATUS_TEXT_CLASS } from '@theme/colour';
import Spinner from '@theme/components/Spinner.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import type { TextPart } from '@theme/varText';
import { computed } from 'vue';
import type { Tone } from '../board/actions';
import { SOLID_CLASS, TONE_TEXT_CLASS } from '../tones';
import type { StatusColor } from '../wire';
import type { Glyph } from './glyphs';

// The label is the accessible name.
const props = defineProps<{
  glyph: Glyph;
  kind: string;
  label: string;
  tip: string;
  tipParts?: readonly TextPart[];
  tone?: Tone;
  color?: StatusColor;
}>();

const cls = computed(() => {
  const g = props.glyph;
  if (g.urgent) {
    return [
      'size-5 rounded-full inline-flex items-center justify-center',
      SOLID_CLASS[props.tone ?? 'red'],
    ];
  }
  if (props.color) return ['inline-flex', STATUS_TEXT_CLASS[props.color]];
  return ['inline-flex', TONE_TEXT_CLASS[props.tone ?? 'grey']];
});
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <span
        role="img"
        class="shrink-0"
        :class="cls"
        :aria-label="label"
        data-testid="ade-tag"
        :data-kind="kind"
        :data-tone="color ? undefined : tone"
        :data-color="color"
        :data-icon="glyph.icon"
        :data-urgent="glyph.urgent || undefined"
      >
        <Spinner
          v-if="glyph.rotating"
          :icon="glyph.icon === 'sync' ? 'sync' : 'loading'"
          label=""
        />
        <CodiconIcon v-else :name="glyph.icon" :size="13" />
      </span>
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails :title="label" :hint="tip" :hint-parts="tipParts" />
    </TooltipContent>
  </Tooltip>
</template>
