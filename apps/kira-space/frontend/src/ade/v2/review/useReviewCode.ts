import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { type ReviewChoice, reviewChoice, reviewChoices } from '../board/reviewCode';
import { refocus, useBranchPick } from '../board/useBranchPick';
import { type BranchRowModel, type CardModel, usePlanModel } from '../plan/usePlanModel';
import { useTaskWrites } from '../plan/useTaskWrites';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';

interface OpenOpts {
  onError?(message: string): void;
}

/** Go focuses an already open window; focus returns to the invoker. */
export function useReviewCode() {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const pick = useBranchPick();
  const { view } = usePlanModel();
  const { openReview: mutation, reviewPending } = useTaskWrites();

  function open(
    taskId: string,
    branchId: string,
    returnTo: HTMLElement | null,
    opts?: OpenOpts,
  ): void {
    delete failures.actionError[taskId];
    mutation.mutate(
      { branchId, taskId },
      {
        onError: (err) => {
          const message = errorText(err);
          if (opts?.onError) return opts.onError(message);
          if (ui.selectedTaskId !== taskId) ui.select(taskId);
          failures.actionError[taskId] = message;
        },
        onSettled: () => refocus(returnTo),
      },
    );
  }

  function openTask(card: CardModel, anchor: HTMLElement | null): void {
    const graph = view.value?.graph;
    if (!graph) return;
    const taskId = card.task.id;
    pick(
      reviewChoices(card, graph).map((c) => ({
        branchId: c.branchId,
        label: c.label,
        disabled: c.disabled,
        hint: c.tip,
      })),
      {
        header: t('space.ade.board.reviewChoice.pick.tooltip'),
        idPrefix: 'ade-review-pick-',
        anchor,
        run: (branchId) => open(taskId, branchId, anchor),
      },
    );
  }

  const choicesOf = (card: CardModel): ReviewChoice[] => {
    const graph = view.value?.graph;
    return graph ? reviewChoices(card, graph) : [];
  };
  const choiceOf = (row: BranchRowModel): ReviewChoice | null => {
    const graph = view.value?.graph;
    return graph ? reviewChoice(row, graph) : null;
  };

  const pendingFor = (branchIds: readonly string[]): boolean =>
    branchIds.some((id) => reviewPending.value.has(id));
  return { open, openTask, choicesOf, choiceOf, pendingFor };
}
