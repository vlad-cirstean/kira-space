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
import { useOpenSession } from '../sessions/useOpenSession';
import { agentsSummary } from './agentsSummary';

// Status bar count of running ADE agents, hidden at zero; a click opens the most urgent session.
const sessionsQuery = useSessions();
const agents = useAgentSessionsStore();
const mode = useModeStore();
const openSession = useOpenSession();

const summary = computed(() =>
  agentsSummary(withTuiActivity(sessionsQuery.data.value?.sessions ?? [], agents.activity)),
);

const ariaLabel = computed(() => {
  const { total, input } = summary.value;
  const parts = [t('common.runningWork.agents.label', { count: total })];
  if (input > 0) parts.push(t('space.statusBar.agents.input.label', { count: input }));
  return t('space.statusBar.agents.aria', { summary: joinList(parts) });
});

const rows = computed(() =>
  summary.value.rows.map((r) => ({ label: activityLabel(r.kind), value: String(r.count) })),
);

function openTop(): void {
  const s = summary.value.topSession;
  if (!s) return;
  mode.setMode('ade');
  void openSession(s.id, s.taskId, s.branchId);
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
    @click="openTop"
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
