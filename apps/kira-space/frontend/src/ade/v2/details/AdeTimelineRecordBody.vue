<script setup lang="ts">
import TextTooltip from '@theme/components/TextTooltip.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import type { TimelineEvent } from '../wire';
import { actorLabel, eventLine } from './timelineLine';

const mailLabel = {
  queued: 'space.ade.timeline.queued.label',
  held: 'space.ade.timeline.held.label',
  sent: 'common.reviewThread.state.sent.label',
  unconfirmed: 'space.ade.timeline.unconfirmed.label',
  delivered: 'space.ade.timeline.delivered.label',
} as const;
// What happens next, for the states that wait on something.
const mailHint = {
  held: 'space.ade.timeline.held.tooltip',
  unconfirmed: 'space.ade.timeline.unconfirmed.tooltip',
} as const;
function hintOf(state: TimelineEvent['mailState']): string {
  return state === 'held' || state === 'unconfirmed' ? t(mailHint[state]) : '';
}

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
  <span v-if="record.fromTitle" :class="[rowMeta, wrap ? '' : 'min-w-0 truncate']">{{
    t('space.ade.timeline.fromTask.label', { title: record.fromTitle })
  }}</span>
  <span v-if="wrap" :class="rowMeta">· <slot name="at" /></span>
  <span v-if="record.reason || record.offRoute" :class="[rowMeta, wrap ? '' : 'min-w-0 truncate']"
    >{{ wrap ? '· ' : '' }}{{ record.reason || t('space.ade.timeline.noReason.label') }}</span
  >
  <TextTooltip v-if="record.offRoute" :text="t('space.ade.timeline.offRoute.tooltip')"
    ><Badge variant="warn" data-testid="ade-timeline-off-route">{{
      t('space.ade.timeline.offRoute.label')
    }}</Badge></TextTooltip
  >
  <template v-if="record.kind === 'message' && record.mailState">
    <TextTooltip v-if="hintOf(record.mailState)" :text="hintOf(record.mailState)"
      ><Badge variant="warn" data-testid="ade-timeline-delivery">{{
        t(mailLabel[record.mailState])
      }}</Badge></TextTooltip
    >
    <Badge v-else data-testid="ade-timeline-delivery">{{ t(mailLabel[record.mailState]) }}</Badge>
  </template>
</template>
