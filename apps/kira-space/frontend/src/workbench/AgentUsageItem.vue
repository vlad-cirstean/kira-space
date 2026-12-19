<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { joinList, t } from '@theme/i18n';
import { TONE_TEXT } from '@theme/lib/statusTone';
import { cn } from '@theme/lib/utils';
import { useIntervalFn, useNow } from '@vueuse/core';
import { formatCompactDuration, formatDateTime, formatRelative } from '@workbench/behaviour/format';
import { TIMING } from '@workbench/behaviour/timing';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import { computed } from 'vue';
import type { AgentUsageWindow } from '../bridge/index';
import { useAgentUsage } from '../state/agentUsage';

const WARN_AT = 80;
const ERROR_AT = 95;

const { data, isError } = useAgentUsage();
const now = useNow({ scheduler: (cb) => useIntervalFn(cb, TIMING.clockTickSlow) });

const windows = computed(() => {
  const d = data.value;
  if (d?.state !== 'ok') return [];
  return [
    {
      short: t('format.relative.unitHour', { count: 5 }),
      label: t('space.settings.agentUsage.fiveHour.label'),
      long: t('space.settings.agentUsage.sessionWindow.label'),
      window: d.fiveHour,
    },
    {
      short: t('format.relative.unitDay', { count: 7 }),
      label: t('space.settings.agentUsage.weekly.label'),
      long: t('space.settings.agentUsage.weekly.label'),
      window: d.sevenDay,
    },
  ].filter(
    (w): w is { short: string; label: string; long: string; window: AgentUsageWindow } =>
      w.window !== null,
  );
});

function percentText(w: { window: AgentUsageWindow }, label: string): string {
  return t('common.progressPercent.label', {
    label,
    percent: Math.round(w.window.usedPercent),
  });
}

const noData = computed(() => t('space.settings.agentUsage.noData.status'));

const readout = computed(() =>
  windows.value.map((w) => {
    const percent = toneOf(w.window.usedPercent);
    return {
      short: w.short,
      value: `${Math.round(w.window.usedPercent)}%`,
      valueClass: cn('font-medium', percent ? TONE_TEXT[percent] : 'text-muted-foreground'),
    };
  }),
);

const ariaLabel = computed(() =>
  t('space.settings.agentUsage.item.aria', {
    summary:
      windows.value.length === 0
        ? t('space.settings.agentUsage.noData.status')
        : joinList(windows.value.map((w) => percentText(w, w.label))),
  }),
);

function toneOf(percent: number): 'warn' | 'error' | undefined {
  if (percent >= ERROR_AT) return 'error';
  if (percent >= WARN_AT) return 'warn';
  return undefined;
}

const tone = computed(() => toneOf(Math.max(0, ...windows.value.map((w) => w.window.usedPercent))));

const rows = computed(() =>
  windows.value.map((w) => {
    const percent = toneOf(w.window.usedPercent);
    const left = formatCompactDuration(
      Math.max(0, Math.round((w.window.resetsAt - now.value.getTime()) / 60_000)) * 60_000,
    );
    return {
      label: w.long,
      value: t('space.settings.agentUsage.line.status', {
        percent: Math.round(w.window.usedPercent),
        when: formatDateTime(w.window.resetsAt),
        left,
      }),
      class: cn('font-medium text-fg', percent && TONE_TEXT[percent]),
    };
  }),
);

const sourceLine = computed(() => {
  const d = data.value;
  if (d?.state !== 'ok') return '';
  const when = formatRelative(d.updatedAt, now.value.getTime());
  return t('space.settings.agentUsage.sourceSession.hint', { when });
});

const detail = computed(() => {
  if (isError.value && windows.value.length === 0)
    return t('space.settings.agentUsage.readFailed.error');
  return data.value?.state === 'waiting' ? t('space.settings.agentUsage.waiting.hint') : '';
});

const hint = computed(() => sourceLine.value || detail.value || undefined);
</script>

<template>
  <StatusBarItem icon="dashboard" :label="ariaLabel" :tone="tone" data-testid="agent-usage-status">
    <span class="inline-flex items-center gap-1.5" data-testid="agent-usage-text"
      ><template v-if="readout.length === 0">{{ noData }}</template
      ><template v-for="(w, i) in readout" :key="w.short"
        ><template v-if="i > 0">{{ ' ' }}<span class="text-subtle">·</span>{{ ' ' }}</template
        ><span class="inline-flex items-baseline gap-1"
          ><span class="text-muted-foreground" data-testid="agent-usage-label">{{
            w.short
          }}</span>{{ ' '
          }}<span :class="w.valueClass" data-testid="agent-usage-value">{{ w.value }}</span></span
        ></template
      ></span
    >
    <template #tip>
      <div data-testid="agent-usage-tooltip">
        <TooltipDetails
          :title="t('space.settings.agentUsage.limits.tooltip')"
          :rows="rows"
          :hint="hint"
        />
      </div>
    </template>
  </StatusBarItem>
</template>
