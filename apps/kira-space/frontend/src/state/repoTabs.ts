import { t } from '@theme/i18n';
import { type RevealRequest, requestReveal } from '../views/repo/reveal';
import { useCodeReposStore } from './coderepos';
import {
  asRepoDiffTab,
  asRepoFileTab,
  defaultLocalFileTabState,
  defaultRepoDiffTabState,
  defaultRepoFileTabState,
  defaultRepoMultiDiffTabState,
  type ReviewRef,
} from './tabDomain';
import { type OpenTabResult, tabsForWorkspace, useTabsStore } from './tabs';
import { openTerminalTab, type TerminalLaunch } from './terminalTabs';
import { GENERAL_WORKSPACE, repoWorkspaceKey, useWorkspaceStore } from './workspace';

// Re-exported from state/terminalTabs.ts, which the Automations module's opener also shares.
export type { TerminalLaunch };

export interface OpenRepoFileOpts {
  preview: boolean;
  // column/endColumn widen the reveal beyond `repoFileTabStateSchema`'s persisted `revealLine`: a search result or go-to-definition match carries a column to restore within this session, not across a restart.
  reveal?: { line: number; column?: number; endColumn?: number };
  /** Non-null opens `path` read-only at that revision instead of the worktree file; part of the tab's identity, so two revisions of one path are two tabs. `undefined`/`null` both mean the worktree file. */
  rev?: string | null;
}

// The repo workspace's file-open entry point: every tree row click and search/quick-open match routes through this, so the preview/pin rules live in openTab.
// Does its own existing-tab lookup instead of `openTab`'s `reuse: true`: openTab's dedupe key (workspaceId, kind, connectionId, path) has no room for `rev`, so one path at two revisions would collide into one tab.
export function openRepoFileTab(
  repoId: string,
  path: string,
  opts: OpenRepoFileOpts,
): OpenTabResult {
  const tabsStore = useTabsStore();
  const revealLine = opts.reveal?.line ?? null;
  const rev = opts.rev ?? null;
  const workspaceId = repoWorkspaceKey(repoId);
  const existing = tabsStore.tabs.find((t) => {
    if ((t.workspaceId ?? null) !== workspaceId || t.path !== path) return false;
    const file = asRepoFileTab(t);
    return file !== null && file.state.rev === rev;
  });
  let result: OpenTabResult;
  if (existing) {
    tabsStore.activateTab(existing.id);
    // A permanent open promotes the workspace's current preview tab, as `openTab`'s reuse branch does; this wrapper's own reuse path never reaches it.
    if (!opts.preview) tabsStore.removeFromPreviewCohort(workspaceId, existing.id);
    result = { id: existing.id, reused: true };
  } else {
    result = tabsStore.openTab(
      'repo-file',
      null,
      path,
      () => defaultRepoFileTabState(revealLine, rev),
      {
        reuse: false,
        workspaceId,
        preview: opts.preview,
      },
    );
  }
  // Apply reveal either way: a fresh tab's makeState() already carries it, so this
  // only does real work for a reused tab (and is a same-value no-op, via skipUnchanged, otherwise).
  if (revealLine !== null) tabsStore.patchRepoFileTabState(result.id, { revealLine });
  // requestReveal moves the cursor when the editor is already mounted and active (a reused tab); patchRepoFileTabState only updates persisted state, which RepoFileView.vue reads on mount.
  if (opts.reveal) requestReveal(result.id, opts.reveal);
  return result;
}

// A file opened from Finder that sits outside every imported repository: a read-only tab in the
// general workspace, deduped by absolute path.
export function openLocalFileTab(path: string, reveal?: RevealRequest): OpenTabResult {
  const tabsStore = useTabsStore();
  const revealLine = reveal?.line ?? null;
  const result = tabsStore.openTab(
    'local-file',
    null,
    path,
    () => ({ ...defaultLocalFileTabState(), revealLine }),
    { reuse: true, workspaceId: GENERAL_WORKSPACE, preview: false },
  );
  if (reveal) {
    if (result.reused) tabsStore.patchLocalFileTabState(result.id, { revealLine: reveal.line });
    requestReveal(result.id, reveal);
  }
  return result;
}

// Opens a permanent tab, not the preview slot (a tree click owns that for the file viewer), like the menu's "Open". openTab's dedupe key lets a diff tab and a file tab for one path coexist; a second "Open changes" activates the existing one.
export function openRepoDiffTab(repoId: string, path: string): OpenTabResult {
  return useTabsStore().openTab('repo-diff', null, path, defaultRepoDiffTabState, {
    reuse: true,
    workspaceId: repoWorkspaceKey(repoId),
    preview: false,
  });
}

// openRepoCommitDiffTab/openRepoReviewDiffTab share this reuse-or-open frame: find a tab over the same (path, left, right, review-or-not) key, replay the preview-cohort fix on a hit, else `openTab` with reuse:false so two revision pairs of one file never collide. `review: null` selects the commit-diff match/build; non-null the review-diff one.
// Reuse branches skip openTab, so they replicate its cohort rules: a pinned open promotes the tab out of the cohort; a preview open of a current member makes it the sole member; a permanent tab is only activated, never demoted.
function reuseOrOpenRepoDiffTab(opts: {
  repoId: string;
  path: string;
  left: string;
  right: string;
  labels: { left: string; right: string };
  review: ReviewRef | null;
  pinned: boolean;
  // Set only by a bulk caller ("Open all changes") — every file after the first in that
  // same loop, so the cohort it started is joined rather than each file evicting the last.
  previewCohort?: boolean;
}): OpenTabResult {
  const tabsStore = useTabsStore();
  const workspaceId = repoWorkspaceKey(opts.repoId);
  const existing = tabsStore.tabs.find((t) => {
    if ((t.workspaceId ?? null) !== workspaceId || t.path !== opts.path) return false;
    const diff = asRepoDiffTab(t);
    if (diff === null || diff.state.left !== opts.left || diff.state.right !== opts.right) {
      return false;
    }
    // Without matching on review too, a single-commit branch whose merge base equals the commit's parent has the same (left, right) pair as its review diff and would reuse that tab with no review layer.
    return opts.review === null
      ? diff.state.review === null
      : diff.state.review !== null && diff.state.review.branch === opts.review.branch;
  });
  if (existing) {
    if (opts.pinned) {
      // A permanent open promotes the workspace's current preview tab, as openTab's reuse branch does; this wrapper's reuse path never reaches it.
      tabsStore.removeFromPreviewCohort(workspaceId, existing.id);
    } else if (!opts.previewCohort && tabsStore.isPreview(existing.id)) {
      // A permanent tab reused by a preview open stays permanent: only a current preview member
      // becomes the sole cohort member. Ordered before activateTab so its saveNow() persists this.
      tabsStore.evictPreviewCohort(workspaceId, existing.id);
    }
    tabsStore.activateTab(existing.id);
    return { id: existing.id, reused: true };
  }
  return tabsStore.openTab(
    'repo-diff',
    null,
    opts.path,
    () =>
      defaultRepoDiffTabState(
        {
          left: opts.left,
          right: opts.right,
          leftLabel: opts.labels.left,
          rightLabel: opts.labels.right,
        },
        opts.review ?? undefined,
      ),
    { reuse: false, workspaceId, preview: !opts.pinned, previewCohort: opts.previewCohort },
  );
}

// A *commit* diff — two revisions of one path, neither of which is the worktree.
export function openRepoCommitDiffTab(
  repoId: string,
  path: string,
  left: string,
  right: string,
  labels: { left: string; right: string },
  pinned: boolean,
  previewCohort?: boolean,
): OpenTabResult {
  return reuseOrOpenRepoDiffTab({
    repoId,
    path,
    left,
    right,
    labels,
    review: null,
    pinned,
    previewCohort,
  });
}

// One commit's whole changed-file set in one tab. `right` (the commit sha) is the tab's `path`, unique per commit, so `openTab`'s `reuse: true` suffices.
export function openRepoMultiDiffTab(
  repoId: string,
  files: string[],
  left: string,
  right: string,
  labels: { left: string; right: string },
  review?: ReviewRef,
): OpenTabResult {
  return useTabsStore().openTab(
    'repo-multi-diff',
    null,
    right,
    () =>
      defaultRepoMultiDiffTabState(
        files,
        { left, right, leftLabel: labels.left, rightLabel: labels.right },
        review,
      ),
    { reuse: true, workspaceId: repoWorkspaceKey(repoId), preview: false },
  );
}

// The review-diff counterpart to openRepoCommitDiffTab. `review` turns on `reviewDecorations.ts`'s comment/mark layer over the same pair; `left` is the merge base or `reviewedAtSha` (the two diff modes), `right` is always `review.branchTip`.
export function openRepoReviewDiffTab(
  repoId: string,
  path: string,
  left: string,
  right: string,
  labels: { left: string; right: string },
  review: ReviewRef,
  pinned: boolean,
  // Mirrors openRepoCommitDiffTab's trailing param.
  previewCohort?: boolean,
): OpenTabResult {
  return reuseOrOpenRepoDiffTab({
    repoId,
    path,
    left,
    right,
    labels,
    review,
    pinned,
    previewCohort,
  });
}

// An uncommitted file of a task branch's worktree, for the review window. Keyed by (path, branch):
// the same path in another branch's worktree is another tab. `left`/`right` are model keys only.
export function openRepoWorkingReviewTab(
  repoId: string,
  path: string,
  branchId: string,
  pinned: boolean,
): OpenTabResult {
  const tabsStore = useTabsStore();
  const workspaceId = repoWorkspaceKey(repoId);
  const existing = tabsStore.tabs.find(
    (t) =>
      (t.workspaceId ?? null) === workspaceId &&
      t.path === path &&
      asRepoDiffTab(t)?.state.working?.branchId === branchId,
  );
  if (existing) {
    if (pinned) tabsStore.removeFromPreviewCohort(workspaceId, existing.id);
    tabsStore.activateTab(existing.id);
    return { id: existing.id, reused: true };
  }
  return tabsStore.openTab(
    'repo-diff',
    null,
    path,
    () =>
      defaultRepoDiffTabState(
        {
          left: `working-head:${branchId}`,
          right: `working:${branchId}`,
          leftLabel: 'HEAD',
          rightLabel: t('space.ade.review.working.right.label'),
        },
        undefined,
        { branchId },
      ),
    { reuse: false, workspaceId, preview: !pinned },
  );
}

// Opens a terminal tab in codeRepoId's workspace rooted at `cwd`; the tab-strip "+" and both GitPanel.vue row menus use it. openRepoWorkspace runs first: a tab must belong to a workspace whose strip is on screen. `launch` seeds the initial command/title/rail colour; omitted, a plain terminal.
// Delegates to state/terminalTabs.ts's openTerminalTab; this function only adds the workspace side effect the Automations opener must not have.
export function openRepoTerminalTab(
  codeRepoId: string,
  cwd: string,
  launch?: TerminalLaunch,
): OpenTabResult {
  useWorkspaceStore().openRepoWorkspace(codeRepoId);
  return openTerminalTab({ workspaceId: repoWorkspaceKey(codeRepoId), cwd, codeRepoId, launch });
}

// The tab-strip "+" and the New shortcut: a terminal at the active repository's root, nothing in General. Not the repo-graph tab's `path` (the workspace key); the real root is on its codeRepoRecord.
export function openActiveRepoTerminal(): void {
  const repoId = useWorkspaceStore().active;
  if (repoId === GENERAL_WORKSPACE) return;
  const record = useCodeReposStore().records.find((r) => r.id === repoId);
  if (!record) return;
  openRepoTerminalTab(repoId, record.root);
}

// Creates repoId's pinned graph tab if missing, activating it only when the workspace has no active tab. Called by openRepoWorkspace and once per restored repo after hydrateTabs (main.ts), never inside hydrateTabs:
// state/tabs.ts already depends on this module for closeWorkspaceTabs, so calling back adds a third link to that cycle.
export function ensureWorkspaceShell(repoId: string): void {
  const tabsStore = useTabsStore();
  const key = repoWorkspaceKey(repoId);
  const tabs = tabsForWorkspace(key);
  if (!tabs.some((t) => t.kind === 'repo-graph')) {
    tabsStore.createPinnedRepoGraphTab(key);
  }
  if (!tabs.some((t) => t.active)) {
    const graph = tabsForWorkspace(key).find((t) => t.kind === 'repo-graph');
    if (graph) tabsStore.activateTab(graph.id);
  }
}
