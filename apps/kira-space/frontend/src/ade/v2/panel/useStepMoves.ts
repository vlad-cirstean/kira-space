import { t } from '@theme/i18n';
import type { MenuItem } from '@workbench/state/contextMenu';
import { type ComputedRef, computed, type MaybeRefOrGetter, toValue } from 'vue';
import { stepMoves } from '../board/stepMoves';
import type { CardModel } from '../plan/usePlanModel';
import { useAdeStageDialogStore } from '../state/adeStageDialog';

export function useStepMoves(card: MaybeRefOrGetter<CardModel>) {
  const stage = useAdeStageDialogStore();
  const moves = computed(() => {
    const c = toValue(card);
    return stepMoves(
      c.blocks,
      c.progress.finished ? 'done' : (c.progress.step?.id ?? c.task.entryStepId),
      c.task.runs,
    );
  });
  const options = computed(() => moves.value.options);
  const at = computed(() => moves.value.at);
  const prev = computed(() => moves.value.prev);
  const next = computed(() => moves.value.next);
  const live = computed(() => moves.value.live);
  const reason = computed(() =>
    live.value ? t('space.ade.board.taskMenu.liveBlocked.tooltip') : '',
  );

  function move(toStepId: string): void {
    stage.open({ taskId: toValue(card).task.id, toStepId });
  }

  /** The step radio group; `lockWhenLive` also disables every option while a run is live. */
  function stepRadio(
    testIdPrefix: string,
    opts: { lockWhenLive?: boolean } = {},
  ): ComputedRef<MenuItem> {
    return computed(() => ({
      type: 'radio',
      id: 'step',
      value: options.value[at.value]?.id ?? null,
      items: options.value.map((o) => ({
        type: 'option',
        id: o.id,
        testId: `${testIdPrefix}${o.id}`,
        value: o.id,
        label: o.name,
        disabled: (opts.lockWhenLive && live.value) || o.skipped,
        hint: o.skipped ? t('common.skipped.status') : undefined,
        run: () => move(o.id),
      })),
    }));
  }

  return { options, at, prev, next, live, reason, move, stepRadio };
}
