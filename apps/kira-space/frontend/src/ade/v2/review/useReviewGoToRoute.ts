import { tryOnScopeDispose } from '@vueuse/core';
import { control } from '../../../bridge/control';
import { setGoToFileRoute } from '../../../repo/git/hostHandlers';
import { useAdeReviewWindowStore } from '../state/adeReviewWindow';

/**
 * Routes the review window's go-to-file through its branch: paths resolve against the branch's
 * worktree, which may not be the main checkout, and a live file opens in that branch's Files
 * window.
 */
export function useReviewGoToRoute(): void {
  const store = useAdeReviewWindowStore();
  setGoToFileRoute({
    get gitRepoId() {
      return store.target?.gitRepoId ?? '';
    },
    resolve: (rev, path) => {
      const branchId = store.target?.branchId ?? '';
      return control.adeTaskFileGoToTarget({ branchId, rev, path });
    },
    openLive: async (path, line) => {
      const branchId = store.target?.branchId ?? '';
      await control.adeTaskOpenFilesWindow({ branchId, path, line });
    },
  });
  tryOnScopeDispose(() => setGoToFileRoute(null));
}
