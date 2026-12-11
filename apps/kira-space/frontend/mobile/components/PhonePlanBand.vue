<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import type { PhoneBand } from '../state/phonePlan';

// Sticky day header: label, off-day marks, planned hours against the cap, overdue and overflow
// notes. Rollover and move are plan writes, so they stay on the computer.
defineProps<{ band: PhoneBand }>();
</script>

<template>
  <header
    class="sticky top-0 z-2 flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-border bg-chrome px-3 py-1.5 text-kira-sm"
    data-testid="plan-band-header"
  >
    <SectionHeading flush :label="band.label" data-testid="plan-band-label" />
    <Badge v-if="band.dayOff" data-testid="plan-band-dayoff">{{
      t('mobile.plan.band.dayOff.label')
    }}</Badge>
    <Badge v-else-if="band.weekend" data-testid="plan-band-weekend">{{
      t('mobile.plan.band.weekend.label')
    }}</Badge>
    <span class="ml-auto flex items-center gap-2 text-subtle">
      <span v-if="band.overdueCount" class="text-warn" data-testid="plan-band-overdue">{{
        t('mobile.plan.band.overdue.label', { count: band.overdueCount })
      }}</span>
      <span
        v-if="band.hours"
        class="tabular-nums"
        :class="band.overHours ? 'text-warn' : ''"
        data-testid="plan-band-hours"
        >{{
          t('mobile.plan.band.hours.label', { hours: band.hours, cap: band.cap })
        }}</span
      >
    </span>
  </header>
</template>
