<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { useAutomationsModule } from '@workbench/automations/module';
import RunElapsed from '@workbench/automations/runs/RunElapsed.vue';
import { keyOf, useScriptTabs } from '@workbench/automations/scriptTabs';
import SmartBadge from '@workbench/automations/smart/SmartBadge.vue';
import { computed } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import AdeChip from '../AdeChip.vue';
import { runReason } from './automationRuns';
import { useChipRuns } from './useChipRuns';

const props = defineProps<{ taskId: string }>();
const ctx = useAutomationsModule();
const tabs = useTabsStore();
const scriptTabs = useScriptTabs();
const { byTask, markSeen } = useChipRuns();
const run = computed(() => byTask.value.get(props.taskId) ?? null);

const tone = computed(() => {
  const state = run.value?.state;
  if (state === 'failed') return 'red';
  return state === 'blocked' ? 'amber' : 'blue';
});
const label = computed(() => {
  const name = run.value?.scriptName ?? '';
  const state = run.value?.state;
  if (state === 'failed') return t('space.common.nameFailed.label', { name });
  return state === 'blocked' ? t('space.ade.automation.chipBlocked.label', { name }) : name;
});
const reason = computed(() => (run.value ? runReason(run.value) : ''));

function open(): void {
  const r = run.value;
  if (!r) return;
  markSeen(r.id);
  ctx.showAutomations();
  if (r.kind === 'smart') {
    scriptTabs.openRun({ ...keyOf(r), runId: r.id, label: r.scriptName });
  } else if (r.terminalId) tabs.activateTab(r.terminalId);
}
</script>

<template>
  <Tooltip v-if="run">
    <TooltipTrigger as-child>
      <button
        type="button"
        class="inline-flex min-w-0 shrink items-center gap-1 border-0 bg-transparent p-0 text-inherit"
        data-testid="ade-automation-chip"
        :data-run-state="run.state"
        @click.stop="open"
      >
        <SmartBadge v-if="run.kind === 'smart'" />
        <AdeChip :label="label" :tone="tone" class="max-w-24 truncate" />
        <RunElapsed
          v-if="run.state === 'running'"
          :run="run"
          class="shrink-0 text-kira-sm text-muted-foreground"
        />
      </button>
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails
        :title="run.scriptName"
        :rows="[{ label: t('common.field.status.label'), value: label }]"
        :hint="reason"
      />
    </TooltipContent>
  </Tooltip>
</template>
