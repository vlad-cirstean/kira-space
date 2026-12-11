<script setup lang="ts">
import type { AppMetricsSample, AppMetricsUsage } from '@shared/protocol/events';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { t } from '@theme/i18n';
import { formatBytes, formatPercent } from '@workbench/behaviour/format';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import { computed } from 'vue';

// Status bar CPU/memory readout; the sample is owned by state/appMetrics.ts.
const props = defineProps<{ sample: AppMetricsSample | null; appName: string }>();

// Headline is the total across app, agent and script processes (5s ticker); the tooltip splits App
// and Agents.
const cpuLabel = computed(() => (props.sample ? formatPercent(props.sample.cpuPercent) : ''));
const memLabel = computed(() => {
  const sample = props.sample;
  return sample ? formatBytes(sample.memoryBytes) : '';
});

const rows = computed(() =>
  props.sample
    ? [
        {
          label: t('workbench.statusBar.metrics.cores.label'),
          value: String(props.sample.logicalCPUs),
        },
      ]
    : [],
);

// App, Agents, Scripts, Total: the three groups are disjoint; the sample's top-level figures are
// their sum.
const breakdown = computed(() => {
  const sample = props.sample;
  if (!sample) return [];
  const line = (group: string, label: string, u: AppMetricsUsage) => ({
    group,
    label,
    cpu: formatPercent(u.cpuPercent),
    memory: formatBytes(u.memoryBytes),
    processes: String(u.processCount),
  });
  return [
    line('app', t('common.module.app.label'), sample.app),
    line('agents', t('common.module.agents.label'), sample.agents),
    line('scripts', t('common.module.scripts.label'), sample.scripts),
    line('total', t('workbench.statusBar.metrics.total.label'), sample),
  ];
});
</script>

<template>
  <StatusBarItem
    v-if="sample"
    icon="pulse"
    as="span"
    :label="t('workbench.statusBar.metrics.aria', { cpu: cpuLabel, memory: memLabel })"
    data-testid="app-metrics"
  >
    <span class="inline-block text-right min-w-[5ch]" data-testid="app-metrics-cpu">{{
      cpuLabel
    }}</span>
    <span class="text-subtle">·</span>
    <span class="inline-block text-right min-w-[9ch]" data-testid="app-metrics-mem">{{
      memLabel
    }}</span>
    <template #tip>
      <TooltipDetails
        :title="t('workbench.statusBar.metrics.tooltip', { app: appName })"
        :rows="rows"
        :hint="t('workbench.statusBar.metrics.interval.hint')"
      >
        <div
          class="grid grid-cols-[auto_repeat(3,auto)] gap-x-3 gap-y-0.5 tabular-nums"
          data-testid="app-metrics-breakdown"
        >
          <div class="contents text-muted-foreground">
            <span />
            <span class="text-right">{{ t('common.metric.cpu.label') }}</span>
            <span class="text-right">{{ t('common.metric.memory.label') }}</span>
            <span class="text-right">{{ t('workbench.statusBar.metrics.processes.label') }}</span>
          </div>
          <div
            v-for="row in breakdown"
            :key="row.group"
            class="contents"
            :class="{ 'font-medium': row.group === 'total' }"
            data-testid="app-metrics-row"
            :data-group="row.group"
          >
            <span>{{ row.label }}</span>
            <span class="text-right" data-col="cpu">{{ row.cpu }}</span>
            <span class="text-right" data-col="memory">{{ row.memory }}</span>
            <span class="text-right" data-col="processes">{{ row.processes }}</span>
          </div>
        </div>
      </TooltipDetails>
    </template>
  </StatusBarItem>
</template>
