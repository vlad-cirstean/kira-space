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

// Re-exported from state/terminalTabs.ts.
export type { TerminalLaunch };

export interface OpenRepoFileOpts {
  preview: boolean;
  // Widen the reveal past persisted `revealLine`: a column to restore this session, not across
  // restarts.
  reveal?: { line: number; column?: number; endColumn?: number };
  /**
   * Non-null opens `path` read-only at that revision; part of tab identity, so revisions are
   * separate tabs.
   */
  rev?: string | null;
}

// The file-open entry point. Own existing-tab lookup: `openTab`'s dedupe key has no `rev`, so one
// path at two revisions would collide.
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
    // A permanent open promotes the current preview tab, as `openTab`'s reuse branch does.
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
  // Reveal either way: a reused tab needs it, a fresh tab's makeState() already has it.
  if (revealLine !== null) tabsStore.patchRepoFileTabState(result.id, { revealLine });
  // requestReveal moves an already-mounted editor; patchRepoFileTabState only updates state
  // RepoFileView reads on mount.
  if (opts.reveal) requestReveal(result.id, opts.reveal);
  return result;
}

// A file from Finder outside every imported repository: read-only tab in the general workspace,
// deduped by absolute path.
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

// Opens a permanent tab, not the preview slot; a second "Open changes" activates the existing one.
export function openRepoDiffTab(repoId: string, path: string): OpenTabResult {
  return useTabsStore().openTab('repo-diff', null, path, defaultRepoDiffTabState, {
    reuse: true,
    workspaceId: repoWorkspaceKey(repoId),
    preview: false,
  });
}

// Reuse-or-open frame keyed by (path, left, right, review). Reuse skips `openTab`, so it replays
// its cohort rules: pinned promotes, preview becomes sole member.
function reuseOrOpenRepoDiffTab(opts: {
  repoId: string;
  path: string;
  left: string;
  right: string;
  labels: { left: string; right: string };
  review: ReviewRef | null;
  pinned: boolean;
  // Set by bulk callers ("Open all changes") for every file after the first, so they join one
  // cohort.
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
    // Match on review too: a single-commit branch's review diff has the same (left, right) and
    // would reuse the commit tab.
    return opts.review === null
      ? diff.state.review === null
      : diff.state.review !== null && diff.state.review.branch === opts.review.branch;
  });
  if (existing) {
    if (opts.pinned) {
      // A permanent open promotes the current preview tab, as `openTab`'s reuse branch does.
      tabsStore.removeFromPreviewCohort(workspaceId, existing.id);
    } else if (!opts.previewCohort && tabsStore.isPreview(existing.id)) {
      // A permanent tab reused by a preview open stays permanent. Ordered before activateTab so
      // saveNow() persists it.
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

// A commit diff: two revisions of one path, neither the worktree.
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

// One commit's changed-file set in one tab; `right` (sha) is the unique `path`, so `reuse: true`
// suffices.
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

// Review-diff twin of openRepoCommitDiffTab: `review` adds the comment/mark layer; `right` is
// `review.branchTip`.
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

// An uncommitted file of a task branch's worktree, keyed by (path, branch); `left`/`right` are
// model keys only.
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

// Opens a terminal tab rooted at `cwd`. openRepoWorkspace runs first: a tab needs a workspace whose
// strip is on screen.
export function openRepoTerminalTab(
  codeRepoId: string,
  cwd: string,
  launch?: TerminalLaunch,
): OpenTabResult {
  useWorkspaceStore().openRepoWorkspace(codeRepoId);
  return openTerminalTab({ workspaceId: repoWorkspaceKey(codeRepoId), cwd, codeRepoId, launch });
}

// Terminal at the active repository's root, not the graph tab's `path` (the workspace key).
export function openActiveRepoTerminal(): void {
  const repoId = useWorkspaceStore().active;
  if (repoId === GENERAL_WORKSPACE) return;
  const record = useCodeReposStore().records.find((r) => r.id === repoId);
  if (!record) return;
  openRepoTerminalTab(repoId, record.root);
}

// Creates the pinned graph tab if missing. Called after hydrateTabs, never inside: state/tabs.ts
// already depends on this module.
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
