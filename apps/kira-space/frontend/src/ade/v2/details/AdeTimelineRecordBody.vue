<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import type { TimelineEvent } from '../wire';
import { actorLabel, eventLine } from './timelineLine';

// A task record's line, actor, reason and badges. Props-only: the desktop row and the phone list
// both place it. `wrap` lets the line and the reason break across lines; the `at` slot, filled
// only when wrapping, puts the time beside the actor.
defineProps<{ record: TimelineEvent; wrap?: boolean }>();
</script>

<template>
  <span :class="wrap ? 'w-full whitespace-normal' : 'min-w-0 truncate'">{{
    eventLine(record)
  }}</span>
  <span class="shrink-0" :class="rowMeta">{{ actorLabel(record.actor) }}</span>
  <span v-if="wrap" :class="rowMeta">· <slot name="at" /></span>
  <span v-if="record.reason || record.offRoute" :class="[rowMeta, wrap ? '' : 'min-w-0 truncate']"
    >{{ wrap ? '· ' : '' }}{{ record.reason || t('space.ade.timeline.noReason.label') }}</span
  >
  <TextTooltip v-if="record.offRoute" :text="t('space.ade.timeline.offRoute.tooltip')"
    ><Badge variant="warn" data-testid="ade-timeline-off-route">{{
      t('space.ade.timeline.offRoute.label')
    }}</Badge></TextTooltip
  >
  <Badge v-if="record.kind === 'message'" data-testid="ade-timeline-delivery">{{
    record.deliveredAt
      ? t('space.ade.timeline.delivered.label')
      : t('space.ade.timeline.queued.label')
  }}</Badge>
</template>
