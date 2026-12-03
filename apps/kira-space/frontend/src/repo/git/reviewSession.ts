/**
 * Review session persistence through the pinned repo-graph tab's state, since the review panel is
 * not a tab. Opaque here: `state/review.ts` validates the snapshot.
 */
import { asRepoGraphTab } from '../../state/tabDomain';
import { tabsForWorkspace, useTabsStore } from '../../state/tabs';
import { repoWorkspaceKey } from '../../state/workspace';

// Exported so views/repo/blameAnnotation.ts finds the pinned graph tab without a second lookup.
export function pinnedGraphTabId(codeRepoId: string): string | null {
  const key = repoWorkspaceKey(codeRepoId);
  return tabsForWorkspace(key).find((t) => t.kind === 'repo-graph')?.id ?? null;
}

/** `review.session.load` answer; `null` for never saved or graph tab not yet created. */
export function loadReviewSession(codeRepoId: string): unknown | null {
  const tabId = pinnedGraphTabId(codeRepoId);
  if (!tabId) return null;
  const tab = asRepoGraphTab(useTabsStore().tabs.find((t) => t.id === tabId));
  return tab?.state.reviewSession ?? null;
}

/** View-state key prefix of a repo's review mount. */
export const reviewKeepKey = (codeRepoId: string): string => `git:review:${codeRepoId}`;

/**
 * `review.session.save` answer; `session: null` clears the resume point. No-op when the pinned tab
 * does not exist yet.
 */
export function saveReviewSession(codeRepoId: string, session: unknown | null): void {
  const tabId = pinnedGraphTabId(codeRepoId);
  if (!tabId) return;
  useTabsStore().patchRepoGraphTabState(tabId, { reviewSession: session });
}
