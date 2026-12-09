import { tryOnScopeDispose } from '@vueuse/core';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { windowKey } from '@workbench/lib/window';
import { queryClient } from '@workbench/state/queryClient';
import { control } from '../../../bridge/control';
import { reviewTargetKey } from '../queries';
import { useAdeReviewWindowStore } from '../state/adeReviewWindow';
import type { ReviewWindowTarget } from '../wire';

function sameTarget(a: ReviewWindowTarget, b: ReviewWindowTarget): boolean {
  return (
    a.gitRepoId === b.gitRepoId &&
    a.branch === b.branch &&
    a.base === b.base &&
    a.worktree === b.worktree &&
    a.changeRequest === b.changeRequest
  );
}

/**
 * Re-reads the window's target when its task changes: the backend recomputes the branch spelling,
 * base and worktree per call, so a window that kept its boot-time target would read and write the
 * wrong review session. A changed target remounts the window.
 */
export function useReviewTargetRefresh(): void {
  const store = useAdeReviewWindowStore();
  let latest = 0;
  async function refresh(): Promise<void> {
    const seq = ++latest;
    const next = await queryClient.fetchQuery({
      queryKey: reviewTargetKey(windowKey),
      queryFn: () => control.adeTaskReviewWindowTarget({ windowKey }),
      staleTime: 0,
    });
    const current = store.target;
    if (seq !== latest || !next || !current || sameTarget(current, next)) return;
    store.replaceTarget(next);
  }
  const names = (taskIds: readonly string[] | null | undefined): boolean => {
    const taskId = store.target?.taskId;
    return !!taskId && (!taskIds || taskIds.length === 0 || taskIds.includes(taskId));
  };
  const offs = [
    control.onAdeTaskBoard((change) => {
      if (names(change.taskIds)) fireAndForget(refresh(), 'reviewTarget');
    }),
    control.onAdeTaskReview((event) => {
      if (event.taskId && names([event.taskId])) fireAndForget(refresh(), 'reviewTarget');
    }),
  ];
  tryOnScopeDispose(() => {
    for (const off of offs) off();
  });
}
