<script setup lang="ts">
import type { CustomScript } from '@shared/domain/scripts';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import RunStatusBadge from '../runs/RunStatusBadge.vue';
import { useScriptRuns } from '../runs/runsQueries';
import { useNextFires } from './scheduleQueries';
import { clockText } from './scheduleText';

// A recurring script row's second line: clock, next fire (or off), last scheduled run.
const props = defineProps<{ script: CustomScript }>();
const schedule = computed(() => props.script.schedule);
const next = useNextFires(
  () => schedule.value?.cron ?? '',
  () => schedule.value?.timezone ?? 'UTC',
  1,
  () => schedule.value?.enabled === true,
);
const { data } = useScriptRuns();
const last = computed(
  () =>
    (data.value ?? []).find((r) => r.scriptId === props.script.id && r.trigger === 'scheduled') ??
    null,
);
const text = computed(() => {
  const s = schedule.value;
  if (!s?.enabled) return t('common.off.status');
  const at = next.data.value?.[0];
  return at === undefined
    ? ''
    : t('automations.schedule.next.label', { times: clockText(at, s.timezone) });
});
</script>

<template>
  <span
    v-if="schedule"
    class="flex min-w-0 items-center gap-1 text-kira-sm text-muted-foreground"
    data-testid="script-schedule-line"
  >
    <CodiconIcon name="watch" :size="12" class="shrink-0" />
    <span data-testid="script-next">{{ text }}</span>
    <RunStatusBadge v-if="last" :state="last.state" />
  </span>
</template>
