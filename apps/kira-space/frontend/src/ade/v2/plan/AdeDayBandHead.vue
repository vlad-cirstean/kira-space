<script setup lang="ts">
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { TimelineBand } from '../board/timeline';

const props = withDefaults(
  defineProps<{
    band: Pick<
      TimelineBand,
      | 'label'
      | 'isToday'
      | 'isPast'
      | 'weekend'
      | 'dayOff'
      | 'isLater'
      | 'isMonday'
      | 'hours'
      | 'overflowHours'
      | 'overdueTaskIds'
    >;
    empty: boolean;
    labelTestid?: string;
  }>(),
  { labelTestid: 'ade-band-label' },
);

const greyed = computed(() => props.band.weekend || props.band.dayOff);
const overdue = computed(() => props.band.overdueTaskIds.length > 0);
const labelClass = computed(() => {
  if (props.band.isToday) return 'text-fg';
  if (greyed.value) return 'text-subtle';
  if (overdue.value) return 'text-tone-amber';
  return props.empty || props.band.isPast ? 'text-subtle' : 'text-fg';
});
const subClass = computed(() => {
  if (greyed.value) return 'text-subtle';
  return props.band.overflowHours > 0 && !props.band.isLater
    ? 'text-tone-red'
    : 'text-muted-foreground';
});
const sub = computed(() => {
  if (props.band.dayOff) return t('common.off.status');
  return props.band.hours ? t('format.relative.unitHour', { count: props.band.hours }) : '';
});
const ruleClass = computed(() => {
  if (props.band.isToday) return 'bg-today';
  return props.band.isMonday || props.band.isLater ? 'bg-border' : 'bg-border/50';
});
</script>

<template>
  <div class="flex h-row items-center gap-2 px-1" data-testid="ade-band-head">
    <div
      class="whitespace-nowrap text-kira-md font-medium"
      :class="[band.dayOff ? 'line-through' : '', labelClass]"
      :data-testid="labelTestid"
    >
      {{ band.label }}
    </div>
    <div v-if="sub" class="text-kira-sm" :class="subClass">{{ sub }}</div>
    <span class="h-px flex-1" :class="ruleClass" aria-hidden="true" data-testid="ade-band-rule" />
    <slot />
  </div>
</template>
