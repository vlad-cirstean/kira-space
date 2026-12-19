<script setup lang="ts">
import AdeDayBandHead from '@ade/plan/AdeDayBandHead.vue';
import { t } from '@theme/i18n';
import type { PhoneBand } from '../state/phonePlan';

// Sticky day head: the desktop day head plus the overdue count. Rollover and move are plan
// writes, so they stay on the computer.
defineProps<{ band: PhoneBand }>();
</script>

<template>
  <header class="sticky top-0 z-2 bg-chrome px-3" data-testid="plan-band-header">
    <AdeDayBandHead :band="band.source" :empty="false" label-testid="plan-band-label">
      <span
        v-if="band.overdueCount"
        class="text-kira-sm text-warn"
        data-testid="plan-band-overdue"
        >{{
          t('mobile.plan.band.overdue.label', { count: band.overdueCount })
        }}</span
      >
    </AdeDayBandHead>
  </header>
</template>
