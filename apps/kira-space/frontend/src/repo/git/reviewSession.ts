/** Session persistence through the pinned repo-graph tab's state, the native counterpart to the extension's `workspaceState`-backed `ReviewSessionStore`. The review panel is not a tab and `repo/state/panelTab.ts` state is in-memory only, which would lose the resume point; the pinned `repo-graph` tab (created once per workspace by `ensureWorkspaceShell`, never closed) already carries one opaque git-ui blob (`repoGraphTabStateSchema.viewState`), and `reviewSession` is a second field of the same shape, mirrored over `viewStateStore.ts`.
 * The value stays opaque to this host: `ReviewView.vue`/`state/review.ts` define and validate `ReviewSessionSnapshot`; this module only stores and retrieves it. */
import { asRepoGraphTab } from '../../state/tabDomain';
import { tabsForWorkspace, useTabsStore } from '../../state/tabs';
import { repoWorkspaceKey } from '../../state/workspace';

// Exported so views/repo/blameAnnotation.ts's click-through finds the pinned graph tab without a second copy of this lookup; hostHandlers.ts's pending-reveal map targets the same tab.
export function pinnedGraphTabId(codeRepoId: string): string | null {
  const key = repoWorkspaceKey(codeRepoId);
  return tabsForWorkspace(key).find((t) => t.kind === 'repo-graph')?.id ?? null;
}

/** `review.session.load`'s native answer. `null` covers both "never saved" and "the pinned graph tab does not exist yet" (graph never mounted): nothing to resume either way. */
export function loadReviewSession(codeRepoId: string): unknown | null {
  const tabId = pinnedGraphTabId(codeRepoId);
  if (!tabId) return null;
  const tab = asRepoGraphTab(useTabsStore().tabs.find((t) => t.id === tabId));
  return tab?.state.reviewSession ?? null;
}

/** View-state key prefix of a repo's review mount (kept filter, selection, rows, scroll). */
export const reviewKeepKey = (codeRepoId: string): string => `git:review:${codeRepoId}`;

/** `review.session.save`'s native answer. `session: null` clears the stored resume point, the "back to branch selection" gesture `clearTarget()` sends. A no-op when the pinned tab does not exist yet, as in `loadReviewSession`: nothing to persist through and nothing worth creating a tab to hold. */
export function saveReviewSession(codeRepoId: string, session: unknown | null): void {
  const tabId = pinnedGraphTabId(codeRepoId);
  if (!tabId) return;
  useTabsStore().patchRepoGraphTabState(tabId, { reviewSession: session });
}
