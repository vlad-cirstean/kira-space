import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
import type { AskItem } from '../board/needsYou';
import { useOpenSession } from '../sessions/useOpenSession';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';

/** What the `!` circle does on click: open the waiting agent's session. */
export function useAttentionAction() {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const openSession = useOpenSession();

  async function run(n: AskItem): Promise<void> {
    delete failures.actionError[n.taskId];
    try {
      await openSession(n.sessionId, n.taskId, n.branchId);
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
