<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { formatCount } from '@theme/format';
import { joinList, t } from '@theme/i18n';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import { computed } from 'vue';
import { useModeStore } from '../../../state/mode';
import { useAgentSessionsStore } from '../../state';
import { activityLabel, withTuiActivity } from '../activity';
import { useSessions } from '../readQueries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { agentsSummary } from './agentsSummary';

// Status bar count of running ADE agents, hidden at zero; a click opens the Needs page with every
// session listed.
const sessionsQuery = useSessions();
const agents = useAgentSessionsStore();
const mode = useModeStore();
const boardUi = useAdeBoardUiStore();

const summary = computed(() =>
  agentsSummary(withTuiActivity(sessionsQuery.data.value?.sessions ?? [], agents.activity)),
);

const ariaLabel = computed(() => {
  const { total, input } = summary.value;
  const parts = [t('common.runningWork.agents.label', { count: total })];
  if (input > 0) parts.push(t('space.ade.allSessions.summaryInput.label', { count: input }));
  return t('space.statusBar.agents.aria', { summary: joinList(parts) });
});

const rows = computed(() =>
  summary.value.rows.map((r) => ({ label: activityLabel(r.kind), value: String(r.count) })),
);

function showAll(): void {
  mode.setMode('ade');
  boardUi.view = 'needs';
  boardUi.showAllSessions = true;
}
</script>

<template>
  <StatusBarItem
    v-if="summary.total > 0"
    icon="robot"
    :label="ariaLabel"
    :tone="summary.input > 0 ? 'warn' : undefined"
    data-testid="status-agents"
    :data-kind="summary.top"
    @click="showAll"
  >
    {{ formatCount(summary.total) }}
    <template #tip>
      <TooltipDetails
        :title="t('space.statusBar.agents.title')"
        :rows="rows"
        :hint="t('space.statusBar.agents.open.hint')"
      />
    </template>
  </StatusBarItem>
</template>
