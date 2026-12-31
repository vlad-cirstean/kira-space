<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { TONE_TEXT_CLASS } from '../tones';
import PrStatusLines from './PrStatusLines.vue';
import { type PrStatus, prGlyph, prStateLabel } from './prGlyph';

// Glyph, then the state and every reported part as text: hover does not reach on a phone.
const props = defineProps<{
  status: PrStatus;
  baseRef?: string;
  testid?: string;
  linePrefix?: string;
}>();

const model = computed(() => prGlyph(props.status));
const stateLine = computed(() => {
  const state = prStateLabel(props.status.state);
  return props.baseRef
    ? t('common.dotPair.label', {
        first: state,
        second: t('space.ade.mainTab.prBase.label', { base: props.baseRef }),
      })
    : state;
});
</script>

<template>
  <span
    class="flex min-w-0 items-start gap-2 text-kira-sm"
    :data-testid="testid"
    :data-pr-state="status.state"
    :data-tone="model.tone"
    :data-checks="model.checks?.key"
    :data-review="model.review ?? undefined"
    :data-mergeable="model.mergeable ?? undefined"
    :data-auto-merge="model.autoMerge ? 'true' : undefined"
    :data-comments="model.comments ?? undefined"
    :data-reviews="model.reviews ?? undefined"
  >
    <span
      class="relative inline-flex size-4.5 shrink-0 items-center justify-center"
      :class="TONE_TEXT_CLASS[model.tone]"
      aria-hidden="true"
    >
      <CodiconIcon :name="model.icon" :size="13" />
      <StatusDot
        v-if="model.checks"
        class="absolute right-0 bottom-0"
        :tone="model.checks.dot"
        :pulse="model.checks.pending"
      />
    </span>
    <span class="flex min-w-0 flex-wrap gap-x-2 gap-y-0.5">
      <span data-part="state">{{ stateLine }}</span>
      <PrStatusLines :lines="model.lines" tinted :line-prefix="linePrefix" />
    </span>
  </span>
</template>
