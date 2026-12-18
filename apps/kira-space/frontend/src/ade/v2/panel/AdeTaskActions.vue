<script setup lang="ts">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import VarText from '@theme/components/VarText.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { errorText } from '@workbench/bridge/codedError';
import { computed } from 'vue';
import AdeOrchestratorStart from '../AdeOrchestratorStart.vue';
import { taskReviewTip } from '../board/reviewCode';
import { refocus, useBranchPick } from '../board/useBranchPick';
import { useTaskFileTargets } from '../files/useTaskFileTargets';
import type { CardModel } from '../plan/usePlanModel';
import { useTaskMenu } from '../plan/useTaskMenu';
import { useOpenFilesWindow } from '../queries';
import { useReviewCode } from '../review/useReviewCode';
import { useAgentStart } from '../sessions/useAgentStart';
import { useAdeDialogsStore } from '../state/adeDialogs';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';

const props = defineProps<{ card: CardModel }>();

const failures = useAdeTaskFailuresStore();
const taskMenu = useTaskMenu(() => props.card);
const agentStart = useAgentStart();
const dialogs = useAdeDialogsStore();
function openMore(ev: MouseEvent): void {
  if (ev.currentTarget instanceof Element) taskMenu.openAt(ev.currentTarget);
}
const reviewCode = useReviewCode();
const choices = computed(() => reviewCode.choicesOf(props.card));
const reviewTip = computed(() => taskReviewTip(choices.value));
const reviewDisabled = computed(
  () =>
    reviewCode.pendingFor(choices.value.map((c) => c.branchId)) ||
    choices.value.every((c) => c.disabled),
);

const openFiles = useOpenFilesWindow();
const pick = useBranchPick();
const { targets } = useTaskFileTargets(() => props.card.task.id);
const hasRepo = computed(() => props.card.rows.length > 0);
const filesDisabled = computed(() => openFiles.isPending.value);
// One row opens at once; several ask which branch's worktree to browse.
function openFilesWindow(ev: MouseEvent): void {
  const taskId = props.card.task.id;
  const anchor = ev.currentTarget as HTMLElement | null;
  delete failures.actionError[taskId];
  pick(
    targets.value.map((x) => ({
      branchId: x.branchId,
      label: x.main
        ? t('space.ade.files.target.main.label', { repo: x.repo })
        : `${x.repo} · ${x.branch}`,
    })),
    {
      header: t('space.ade.files.pick.tooltip'),
      idPrefix: 'ade-files-pick-',
      anchor,
      run: (branchId) =>
        openFiles.mutate(
          { branchId },
          {
            onError: (err) => {
              failures.actionError[taskId] = errorText(err);
            },
            onSettled: () => refocus(anchor),
          },
        ),
    },
  );
}
</script>

<template>
  <AdeOrchestratorStart :task="card.task" @start="agentStart.startTask(card.task.id)" />
  <TooltipIconButton
    icon="archive"
    :text="t('space.common.archive.label')"
    :label="t('space.common.archive.label')"
    disabled-trigger
    :disabled="taskMenu.archivePending()"
    data-testid="ade-panel-archive"
    @click="dialogs.archive(card.task.id)"
  />
  <TooltipIconButton
    v-if="choices.length"
    :icon="ICON.reviewCode"
    :text="t('space.ade.board.taskMenu.reviewCode.label')"
    :label="t('space.ade.board.taskMenu.reviewCode.label')"
    disabled-trigger
    :disabled="reviewDisabled"
    data-testid="ade-panel-review"
    @click="(ev: MouseEvent) => reviewCode.openTask(card, ev.currentTarget as HTMLElement)"
  >
    <VarText :parts="reviewTip" />
  </TooltipIconButton>
  <TooltipIconButton
    v-if="hasRepo"
    :icon="ICON.taskFiles"
    :text="t('common.module.files.label')"
    :label="t('space.ade.panel.files.tooltip')"
    disabled-trigger
    :disabled="filesDisabled"
    data-testid="ade-panel-files"
    @click="openFilesWindow"
  />
  <TooltipIconButton
    icon="ellipsis"
    :label="t('common.moreActions.tooltip')"
    class="shrink-0"
    data-testid="ade-panel-more"
    @click="openMore"
  />
</template>
