<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Button } from '@theme/components/ui/button';
import { TooltipDisabledTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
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
  <TextTooltip v-if="choices.length" :parts="reviewTip">
    <TooltipDisabledTrigger :disabled="reviewDisabled">
      <Button
        variant="toolbar"
        size="kira"
        :disabled="reviewDisabled"
        data-testid="ade-panel-review"
        @click="(ev: MouseEvent) => reviewCode.openTask(card, ev.currentTarget as HTMLElement)"
      >
        <CodiconIcon name="git-compare" :size="13" />
        {{ t('space.ade.board.taskMenu.reviewCode.label') }}
      </Button>
    </TooltipDisabledTrigger>
  </TextTooltip>
  <TextTooltip v-if="hasRepo" :text="t('space.ade.panel.files.tooltip')">
    <TooltipDisabledTrigger :disabled="filesDisabled">
      <Button
        variant="toolbar"
        size="kira"
        :disabled="filesDisabled"
        class="shrink-0"
        data-testid="ade-panel-files"
        @click="openFilesWindow"
      >
        <CodiconIcon name="list-tree" :size="13" />
        {{ t('common.module.files.label') }}
      </Button>
    </TooltipDisabledTrigger>
  </TextTooltip>
  <TooltipIconButton
    icon="ellipsis"
    :label="t('common.moreActions.tooltip')"
    class="shrink-0"
    data-testid="ade-panel-more"
    @click="openMore"
  />
</template>
