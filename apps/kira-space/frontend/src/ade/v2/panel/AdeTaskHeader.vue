<script setup lang="ts">
import DetailHeader from '@theme/components/DetailHeader.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { Input } from '@theme/components/ui/input';
import { t } from '@theme/i18n';
import { useInlineEdit } from '@workbench/behaviour/inlineEdit';
import { computed } from 'vue';
import HostBadge from '../../../hosts/HostBadge.vue';
import AdeOrchestratorBadge from '../AdeOrchestratorBadge.vue';
import AdeOrchestratorState from '../AdeOrchestratorState.vue';
import AdeWaitChips from '../AdeWaitChips.vue';
import AdeAutomationsBlock from '../automation/AdeAutomationsBlock.vue';
import { taskPatch } from '../board/panelFacts';
import type { CardModel } from '../plan/usePlanModel';
import { useTaskMenu } from '../plan/useTaskMenu';
import { useUpdateTask } from '../queries';
import { useTaskLaunch } from '../sessions/useTaskLaunch';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import AdePanelForwardBar from './AdePanelForwardBar.vue';

const props = defineProps<{ card: CardModel }>();

const failures = useAdeTaskFailuresStore();
const update = useUpdateTask();
const taskMenu = useTaskMenu(() => props.card);
const launch = useTaskLaunch(() => props.card.task.id);

const titleEdit = useInlineEdit({
  source: () => props.card.task.title,
  commit: async (title) => {
    await update.mutateAsync({ taskId: props.card.task.id, patch: taskPatch({ title }) });
  },
  // A task without a Jira key needs its title.
  get allowEmpty() {
    return Boolean(props.card.task.jira);
  },
});

const label = computed(() =>
  props.card.parked ? t('space.ade.board.notMerging.label') : props.card.status.text,
);
</script>

<template>
  <DetailHeader flush class="px-3 pt-2 pb-1" @contextmenu="taskMenu.open">
    <template #leading>
      <Badge v-if="card.parked" variant="default">{{ label }}</Badge>
      <Badge v-else data-testid="ade-panel-status">{{ label }}</Badge>
      <span
        v-if="card.status.waitingOn"
        class="text-kira-sm text-muted-foreground"
        data-testid="ade-panel-waiting-on"
        >{{
          card.status.waitingOn
        }}</span
      >
      <AdeOrchestratorBadge v-if="card.orchestrator" />
      <AdeOrchestratorState
        :task="card.task"
        :can-start="launch.usable.value"
        @start="launch.startFirst()"
      />
      <AdeWaitChips :items="card.waits" />
      <HostBadge :host-id="card.task.hostId" />
      <Badge v-if="card.blocked" variant="error" data-testid="ade-panel-blocked">{{
        t('space.common.status.blocked.status')
      }}</Badge>
    </template>
    <template #control>
      <Input
        :model-value="titleEdit.text.value"
        :placeholder="card.defaultTitle"
        :aria-label="t('common.field.name.label')"
        appearance="inline"
        size="fluid"
        class="min-w-0 flex-1 text-kira-lg font-medium text-ellipsis"
        data-testid="ade-panel-title"
        @update:model-value="titleEdit.onInput"
        @blur="titleEdit.onCommit"
        @keydown="titleEdit.onKeydown"
      />
    </template>
    <Alert v-if="titleEdit.error.value" variant="error" data-testid="ade-title-error"
      ><AlertDescription>{{ titleEdit.error.value }}</AlertDescription></Alert
    >
    <Alert
      v-if="failures.actionError[card.task.id]"
      variant="error"
      data-testid="ade-panel-action-error"
      ><AlertDescription>{{ failures.actionError[card.task.id] }}</AlertDescription></Alert
    >
    <AdePanelForwardBar v-if="!card.review" :task-id="card.task.id" />
    <AdeAutomationsBlock :task-id="card.task.id" />
    <Alert v-if="card.review" variant="info" data-testid="ade-panel-review-note"
      ><AlertDescription>{{
        t('space.ade.taskPanel.reviewNote.body', {
          owner: card.task.owner || t('space.ade.taskPanel.someone.label'),
        })
      }}</AlertDescription></Alert
    >
  </DetailHeader>
</template>
