<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import DetailHeader from '@theme/components/DetailHeader.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { useMutationAction } from '@workbench/behaviour/asyncAction';
import { formatDateTime } from '@workbench/behaviour/format';
import { computed, ref, watch } from 'vue';
import AdeChip from '../AdeChip.vue';
import AdeOrchestratorBadge from '../AdeOrchestratorBadge.vue';
import AdeParentChip from '../AdeParentChip.vue';
import { statusOf } from '../board/status';
import AdeDetailsTab from '../details/AdeDetailsTab.vue';
import { type CardModel, type ParentModel, usePlanModel } from '../plan/usePlanModel';
import { useRestoreTask } from '../queries';
import AdeSessionsTab from '../sessions/AdeSessionsTab.vue';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdePanelTabsStore } from '../state/adePanelTabs';
import type { ArchivedTask } from '../wire';
import AdeMainTab from './AdeMainTab.vue';
import AdePanelFrame from './AdePanelFrame.vue';
import AdeTaskActions from './AdeTaskActions.vue';
import AdeTaskHeader from './AdeTaskHeader.vue';

// Task mode, live (`card`) or archived (`archived`, read-only; set exactly one). Live: header, then
// Main, Details and Sessions tabs. Archived: Details and Sessions, with Restore to edit again.
const props = defineProps<{ card?: CardModel; archived?: ArchivedTask }>();

const ui = useAdeBoardUiStore();
const tabs = useAdePanelTabsStore();
const { model, history, sessions, repoLabel } = usePlanModel();

const task = computed(() => (props.card ? props.card.task : props.archived!.task));
const tab = computed({
  get: () => {
    const v = tabs.taskTab(task.value.id);
    return !props.card && v === 'main' ? 'details' : v;
  },
  set: (v) => {
    if (props.card && v === 'sessions') tabs.requestAgentFocus(task.value.id);
    tabs.setTaskTab(task.value.id, v);
  },
});
// Details mounts on its first visit and then stays mounted (hidden) while the panel shows this task,
// so a return neither refetches its links nor re-renders the chain. Panel-local: no shared state.
const detailsSeenFor = ref<string | null>(null);
watch(
  [tab, () => task.value.id],
  ([t, id]) => {
    if (t === 'details') detailsSeenFor.value = id;
  },
  { immediate: true },
);
const detailsMounted = computed(() => detailsSeenFor.value === task.value.id);
const sessionCount = computed(
  () =>
    sessions.value.filter(
      (x) => x.taskId === task.value.id && (!props.card || x.state === 'running'),
    ).length,
);
const tabItems = computed(() => [
  ...(props.card ? [{ value: 'main' as const, label: t('common.main.label') }] : []),
  { value: 'details' as const, label: t('common.details.title') },
  {
    value: 'sessions' as const,
    label: t('space.common.sessions.label'),
    count: sessionCount.value,
  },
]);
const branches = computed(() =>
  props.card
    ? props.card.rows.map((r) => r.branch)
    : props.archived!.branches.filter((b) => !b.removed),
);

function showSession(sessionId: string): void {
  tabs.selectSession(task.value.id, sessionId);
  ui.revealSessionId = sessionId;
  tab.value = 'sessions';
}

// Archived only: Restore, then the live task opens.
const restore = useRestoreTask();
const restoring = useMutationAction(restore);
watch(
  () => task.value.id,
  () => restoring.reset(),
);
async function onRestore(): Promise<void> {
  if (await restoring.run({ taskId: task.value.id })) ui.openTask(task.value.id);
}

const archivedTitle = computed(
  () => task.value.title || history.value.find((h) => h.taskId === task.value.id)?.title || '',
);
const archivedStatus = computed(() =>
  model.value ? statusOf(task.value, model.value.board.statuses) : null,
);
const archivedParent = computed<ParentModel | null>(() => {
  const { parentId, parentTitle, parentArchived } = task.value;
  return parentId
    ? { id: parentId, title: parentTitle ?? '', archived: parentArchived ?? true }
    : null;
});
const stepText = computed(() => {
  const wf = task.value.workflow;
  if (!wf) return '';
  const step =
    task.value.entryStepId === 'done'
      ? t('common.done.status')
      : (wf.steps.find((x) => x.id === task.value.entryStepId)?.name ?? '');
  return step ? `${wf.name} · ${step}` : wf.name;
});
const facts = computed(() => {
  const a = props.archived;
  if (!a) return '';
  const repos = [
    ...new Set(a.branches.filter((b) => !b.removed).map((b) => repoLabel(b.codeRepoId))),
  ].join(' · ');
  return [repos, stepText.value, task.value.est, formatDateTime(a.archivedAt)]
    .filter(Boolean)
    .join(' · ');
});
</script>

<template>
  <AdePanelFrame v-model="tab" :color-slot="task.color" :tabs="tabItems">
    <template #actions>
      <AdeTaskActions v-if="card" :card="card" />
      <Button
        v-else
        variant="toolbar"
        size="kira"
        :pending="restore.isPending.value"
        data-testid="ade-archived-restore"
        @click="onRestore"
        ><CodiconIcon name="discard" :size="13" />{{ t('common.action.restore.label') }}
      </Button>
    </template>
    <template #header>
      <AdeTaskHeader v-if="card" :card="card" />
      <DetailHeader v-else wrap :title="archivedTitle" title-testid="ade-panel-title">
        <template #leading>
          <Badge variant="default">{{ t('space.ade.panel.archived.label') }}</Badge>
          <AdeChip
            v-if="archivedStatus"
            :label="archivedStatus.name"
            :color="archivedStatus.color"
            data-testid="ade-panel-status"
          />
          <AdeOrchestratorBadge v-if="task.kind === 'orchestrator'" />
          <AdeParentChip
            v-if="archivedParent"
            :parent="archivedParent"
            @select="ui.select(task.parentId ?? '')"
          />
        </template>
        <template #description>
          <div class="truncate" data-testid="ade-panel-facts">{{ facts }}</div>
          <div>{{ t('space.ade.archived.restore.hint') }}</div>
        </template>
        <Alert v-if="restoring.error.value" variant="error" data-testid="ade-archived-restore-error"
          ><AlertDescription>{{ restoring.error.value }}</AlertDescription></Alert
        >
        <Alert v-if="ui.actionError[task.id]" variant="error" data-testid="ade-panel-action-error"
          ><AlertDescription>{{ ui.actionError[task.id] }}</AlertDescription></Alert
        >
      </DetailHeader>
    </template>
    <AdeMainTab v-if="card && tab === 'main'" :card="card" />
    <AdeSessionsTab v-else-if="tab === 'sessions'" :task-id="task.id" :archived="archived" />
    <AdeDetailsTab
      v-if="detailsMounted"
      v-show="tab === 'details'"
      :task="task"
      :branches="branches"
      :active="tab === 'details'"
      :readonly="!card"
      @open-session="showSession"
    />
  </AdePanelFrame>
</template>
