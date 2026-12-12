<script setup lang="ts">
import { useAgentInfo } from '@workbench/agent/agentInfo';
import { useAutomationsModule } from '@workbench/automations/module';
import AppMetricsItem from '@workbench/components/AppMetricsItem.vue';
import RunningOpsStatusItem from '@workbench/components/RunningOpsStatusItem.vue';
import StatusBarBase from '@workbench/components/StatusBar.vue';
import UpdateAvailableItem from '@workbench/components/UpdateAvailableItem.vue';
import EnvironmentStatusItem from '@workbench/environments/EnvironmentStatusItem.vue';
import { type RunningOpItem, useRunningAutomationItems } from '@workbench/state/runningOps';
import { computed } from 'vue';
import AdeAgentsStatusItem from '../ade/v2/status/AdeAgentsStatusItem.vue';
import { useAppMetricsStore } from '../state/appMetrics';
import { useAppUpdateStore } from '../state/appUpdate';
import { useModeStore } from '../state/mode';
import { useOpsStore } from '../state/ops';
import { useSettingsStore } from '../state/settings';
import { TAB_KINDS } from '../state/tabKinds';
import { useTabsStore } from '../state/tabs';
import { useConnectionsStore } from '../studio/state/connections';
import AgentUsageItem from './AgentUsageItem.vue';

const appMetricsStore = useAppMetricsStore();
const appUpdateStore = useAppUpdateStore();
const modeStore = useModeStore();
const settingsStore = useSettingsStore();
const { info: agentInfo } = useAgentInfo();
const opsStore = useOpsStore();
const connectionsStore = useConnectionsStore();
const tabsStore = useTabsStore();
const automations = useAutomationsModule();
const automationItems = useRunningAutomationItems();

// Background rows are sub-second tracker reads; the panel hides them by default, so the widget
// skips them.
const opItems = computed<RunningOpItem[]>(() =>
  opsStore.records
    .filter((r) => r.status === 'running' && !r.background)
    .map((r) => {
      if (r.category !== 'db') {
        return {
          id: r.id,
          label: r.kind,
          detail: r.subject || r.repoName,
          startedAt: Date.parse(r.startedAt),
          canStop: r.cancellable,
          stop: () => void opsStore.cancelOp(r.id),
        };
      }
      const tab = r.tabId ? tabsStore.tabs.find((x) => x.id === r.tabId) : undefined;
      return {
        id: r.id,
        label: connectionsStore.connectionRecord(r.connectionId)?.name ?? r.kind,
        detail: tab ? `${r.kind} · ${TAB_KINDS[tab.kind].title(tab)}` : r.kind,
        startedAt: Date.parse(r.startedAt),
        canStop: r.cancellable,
        stop: () => void opsStore.cancelOp(r.id),
      };
    }),
);
const items = computed(() => [...opItems.value, ...automationItems.value]);
</script>

<template>
  <StatusBarBase>
    <template #left-extra>
      <!-- Context: app-wide first so module items never shift it. -->
      <UpdateAvailableItem
        v-if="appUpdateStore.available"
        :target-version="appUpdateStore.targetVersion"
        :newest-version="appUpdateStore.newestVersion"
        :stepped="appUpdateStore.stepped"
        :current-version="appUpdateStore.currentVersion"
        @open="appUpdateStore.openUpdateDialog()"
      />
      <EnvironmentStatusItem />
      <!-- Agent usage limits, ADE module only, for a provider that reports them. -->
      <AgentUsageItem
        v-if="modeStore.active === 'ade' && settingsStore.agent.usageEnabled && agentInfo.usage"
      />
    </template>
    <template #right>
      <AdeAgentsStatusItem />
      <RunningOpsStatusItem :items="items" @open="automations.showOperations()" />
      <AppMetricsItem :sample="appMetricsStore.sample" :app-name="appUpdateStore.appName" />
    </template>
  </StatusBarBase>
</template>
