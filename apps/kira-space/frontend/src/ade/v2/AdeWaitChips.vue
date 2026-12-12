<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { type NeedsItem, needsKindLabel, WAIT_TONE, waitKinds } from './board/needsYou';

// What a task waits on, one chip per kind in urgency order. `max` folds the rest into `+n`.
const props = defineProps<{ items: readonly NeedsItem[]; max?: number }>();

const kinds = computed(() => waitKinds(props.items));
const shown = computed(() => (props.max ? kinds.value.slice(0, props.max) : kinds.value));
const hidden = computed(() => kinds.value.slice(shown.value.length));
const whatOf = (kind: string): string =>
  props.items
    .filter((n) => n.kind === kind)
    .map((n) => n.what)
    .join('\n');
</script>

<template>
  <template v-if="kinds.length">
    <TextTooltip v-for="kind in shown" :key="kind" :text="whatOf(kind)">
      <span class="inline-flex" data-testid="ade-wait" :data-kind="kind"
        ><Badge :variant="WAIT_TONE[kind]">{{ needsKindLabel(kind) }}</Badge></span
      >
    </TextTooltip>
    <TextTooltip v-if="hidden.length" :text="hidden.map(needsKindLabel).join(', ')">
      <Badge data-testid="ade-wait-more">{{
        t('common.moreCount.label', { count: hidden.length })
      }}</Badge>
    </TextTooltip>
  </template>
</template>
