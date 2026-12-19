<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Progress } from '@theme/components/ui/progress';
import { joinList, t } from '@theme/i18n';
import { TONE_TEXT } from '@theme/lib/statusTone';
import { cn } from '@theme/lib/utils';
import { useIntervalFn, useNow } from '@vueuse/core';
import { formatCompactDuration, formatDateTime, formatRelative } from '@workbench/behaviour/format';
import { TIMING } from '@workbench/behaviour/timing';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import ToolbarSeparator from '@workbench/components/ToolbarSeparator.vue';
import { computed } from 'vue';
import type { AgentUsageWindow } from '../bridge/index';
import { useAgentUsage } from '../state/agentUsage';

const WARN_AT = 80;
const ERROR_AT = 95;

const { data, isError, isPending } = useAgentUsage();
const now = useNow({ scheduler: (cb) => useIntervalFn(cb, TIMING.clockTickSlow) });

const windows = computed(() => {
  const d = data.value;
  if (d?.state !== 'ok') return [];
  return [
    {
      key: 'fiveHour',
      short: t('format.relative.unitHour', { count: 5 }),
      label: t('space.settings.agentUsage.fiveHour.label'),
      long: t('space.settings.agentUsage.sessionWindow.label'),
      window: d.fiveHour,
    },
    {
      key: 'sevenDay',
      short: t('format.relative.unitDay', { count: 7 }),
      label: t('space.settings.agentUsage.weekly.label'),
      long: t('space.settings.agentUsage.weekly.label'),
      window: d.sevenDay,
    },
  ].filter(
    (
      w,
    ): w is { key: string; short: string; label: string; long: string; window: AgentUsageWindow } =>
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

const BAR_TONE = { warn: 'bg-warn', error: 'bg-error' } as const;

const readout = computed(() =>
  windows.value.map((w) => {
    const percent = toneOf(w.window.usedPercent);
    return {
      key: w.key,
      short: w.short,
      value: `${Math.round(w.window.usedPercent)}%`,
      valueClass: cn('font-medium', percent ? TONE_TEXT[percent] : 'text-fg'),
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
    const left = formatCompactDuration(
      Math.max(0, Math.round((w.window.resetsAt - now.value.getTime()) / 60_000)) * 60_000,
    );
    const percent = Math.round(w.window.usedPercent);
    const tone = toneOf(w.window.usedPercent);
    return {
      key: w.key,
      label: w.long,
      percent,
      usedClass: cn('font-medium text-fg', tone && TONE_TEXT[tone]),
      barClass: tone && BAR_TONE[tone],
      note: t('space.settings.agentUsage.resets.status', {
        when: formatDateTime(w.window.resetsAt),
        left,
      }),
      noteTestid: 'agent-usage-tip-reset',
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
  if (data.value?.state === 'waiting') return t('space.settings.agentUsage.waiting.hint');
  return isPending.value ? t('space.settings.agentUsage.reading.loading') : '';
});

const hint = computed(() => sourceLine.value || detail.value || undefined);
</script>

<template>
  <ToolbarSeparator visible data-testid="agent-usage-lead-divider" />
  <StatusBarItem icon="dashboard" :label="ariaLabel" :tone="tone" data-testid="agent-usage-status">
    <span class="inline-flex items-center gap-1.5" data-testid="agent-usage-text">
      <template v-if="readout.length === 0">{{ noData }}</template>
      <template v-for="(w, i) in readout" :key="w.key">
        <ToolbarSeparator v-if="i > 0" visible data-testid="agent-usage-divider" />
        <span
          class="inline-flex items-baseline gap-1"
          data-testid="agent-usage-window"
          :data-window="w.key"
        >
          <span class="font-normal text-muted-foreground" data-testid="agent-usage-label">{{
            w.short
          }}</span>{{ ' '
          }}<span class="tabular-nums" :class="w.valueClass" data-testid="agent-usage-value">{{
            w.value
          }}</span>
        </span>
      </template>
    </span>
    <template #tip>
      <div data-testid="agent-usage-tooltip">
        <TooltipDetails
          :title="t('space.settings.agentUsage.limits.tooltip')"
          :rows="rows"
          :hint="hint"
        >
          <template v-for="r in rows" :key="r.key" #[`row-${r.key}`]>
            <span class="block" :class="r.usedClass" data-testid="agent-usage-tip-used">{{
              t('space.settings.agentUsage.used.status', { percent: r.percent })
            }}</span>
            <Progress
              class="my-1 h-1 w-40"
              :model-value="r.percent"
              :indicator-class="r.barClass"
              aria-hidden="true"
              data-testid="agent-usage-tip-bar"
            />
          </template>
        </TooltipDetails>
      </div>
    </template>
  </StatusBarItem>
</template>
