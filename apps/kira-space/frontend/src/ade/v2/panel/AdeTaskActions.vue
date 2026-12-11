<script setup lang="ts">
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import VarText from '@theme/components/VarText.vue';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { errorText } from '@workbench/bridge/codedError';
import { computed } from 'vue';
import { taskReviewTip } from '../board/reviewCode';
import type { CardModel } from '../plan/usePlanModel';
import { useTaskMenu } from '../plan/useTaskMenu';
import { useOpenFilesWindow } from '../queries';
import { useReviewCode } from '../review/useReviewCode';
import AdeTaskActionButton from '../run/AdeTaskActionButton.vue';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';

const props = defineProps<{ card: CardModel }>();

const failures = useAdeTaskFailuresStore();
const taskMenu = useTaskMenu(() => props.card);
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
const hasRepo = computed(() => props.card.rows.length > 0);
const filesDisabled = computed(() => openFiles.isPending.value);
function openFilesWindow(ev: MouseEvent): void {
  const taskId = props.card.task.id;
  const returnTo = ev.currentTarget as HTMLElement | null;
  delete failures.actionError[taskId];
  openFiles.mutate(
    { taskId },
    {
      onError: (err) => {
        failures.actionError[taskId] = errorText(err);
      },
      onSettled: () => {
        if (returnTo?.isConnected) returnTo.focus({ preventScroll: true });
      },
    },
  );
}
</script>

<template>
  <AdeTaskActionButton :card="card" />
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
