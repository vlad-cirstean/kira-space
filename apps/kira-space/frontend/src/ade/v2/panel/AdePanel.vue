<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import QueryState from '@workbench/components/QueryState.vue';
import { computed, watch } from 'vue';
import { usePlanModel } from '../plan/usePlanModel';
import { useArchivedTask } from '../readQueries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeNoteComposerStore } from '../state/adeNoteComposer';
import { useAdePanelTabsStore } from '../state/adePanelTabs';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import AdePanelPane from './AdePanelPane.vue';
import AdeTaskPanel from './AdeTaskPanel.vue';

const ui = useAdeBoardUiStore();
const tabs = useAdePanelTabsStore();
const composer = useAdeNoteComposerStore();
const failures = useAdeTaskFailuresStore();
const { model, history } = usePlanModel();

watch(
  () => model.value?.board,
  (b) => {
    if (!b) return;
    const taskIds = new Set(b.tasks.map((x) => x.id));
    tabs.prune(taskIds);
    composer.prune(taskIds);
    failures.prune(taskIds);
  },
);

const card = computed(() =>
  ui.selectedTaskId ? (model.value?.cardFor(ui.selectedTaskId) ?? null) : null,
);
/** It left the board and survives in History. */
const archivedId = computed(() =>
  !card.value && history.value.some((h) => h.taskId === ui.selectedTaskId)
    ? ui.selectedTaskId
    : null,
);
const archived = useArchivedTask(archivedId);
</script>

<template>
  <AdePanelPane>
    <AdeTaskPanel v-if="model && card" :card="card" />
    <QueryState v-else-if="archivedId" :query="archived">
      <template #default="{ data }">
        <AdeTaskPanel :archived="data" />
      </template>
    </QueryState>
    <EmptyState
      v-else-if="model"
      fill
      icon="tasklist"
      :title="t('space.ade.panel.empty')"
      :description="t('space.ade.panel.emptyHint')"
      data-testid="ade-panel-empty"
    />
    <EmptyState v-else fill loading :title="t('space.ade.plan.view.loading.loading')" />
  </AdePanelPane>
</template>
