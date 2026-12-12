import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
import type { AskItem } from '../board/needsYou';
import { useOpenSession } from '../sessions/useOpenSession';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeOpsStore } from '../state/adeOps';
import { useAdeTakeOverStore } from '../state/adeTakeOver';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import { runsTarget } from '../state/opTarget';
import { useRepoGate } from '../state/useRepoGate';
import { useServicesGate } from '../state/useServicesGate';
import { useTaskWrites } from './useTaskWrites';

/** What the `!` circle does on click. */
export function useAttentionAction() {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const takeOver = useAdeTakeOverStore();
  const openSession = useOpenSession();
  const { retry, resume } = useTaskWrites();
  const ops = useAdeOpsStore();
  const { opAfterRepo } = useRepoGate();
  const { ensureServices } = useServicesGate();

  /** Chip on the card, toast on failure, task selected. */
  async function op(
    kind: 'retry' | 'resume',
    target: string,
    n: AskItem,
    call: () => Promise<unknown>,
  ): Promise<void> {
    const ok = await opAfterRepo(n.taskId, call, (fn) =>
      ops.run({ id: `${kind}:${target}`, kind, taskId: n.taskId }, fn),
    );
    if (!ok) ui.select(n.taskId);
  }

  async function run(n: AskItem): Promise<void> {
    delete failures.actionError[n.taskId];
    try {
      switch (n.action) {
        case 'Take over':
          await takeOver.request(n.sessionId);
          break;
        case 'Open':
          await openSession(n.sessionId, n.taskId, n.branchId);
          break;
        case 'Retry':
          if (!(await ensureServices(n.taskId))) return;
          await op('retry', runsTarget(n.runIds, n.taskId, n.stepId), n, () =>
            Promise.all(n.runIds.map((runId) => retry.mutateAsync({ runId }))),
          );
          break;
        case 'Resume':
          if (!(await ensureServices(n.taskId))) return;
          await op('resume', runsTarget(n.runIds, n.taskId, n.stepId), n, () =>
            Promise.all(n.runIds.map((runId) => resume.mutateAsync({ runId }))),
          );
          break;
      }
    } catch (err) {
      failures.actionError[n.taskId] = errorText(err);
      ui.select(n.taskId);
    }
  }

  /** A repeat click must not run it twice. */
  const guarded = useAsyncAction(run);
  const busy = guarded.pending;
  async function perform(n: AskItem): Promise<void> {
    if (!busy.value) await guarded.run(n);
  }

  return { perform, busy };
}
