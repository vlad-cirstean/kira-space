import { worktreeLabel } from '@kira/git-core';
import type { WorktreeEntry } from '@kira/git-ipc';
import { errorText } from '@workbench/bridge/codedError';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { computed, shallowReactive, watch } from 'vue';
import { useCodeReposStore } from '../../state/coderepos';
import { useWorkspaceStore } from '../../state/workspace';
import { onGitRepoEvent } from '../git/gitCall';
import { type GitRepoHold, holdGitRepo } from '../git/repoHolds';
import { createPerRepoState } from './perRepo.ts';
import { useRepoLinksStore } from './repoLinks';
import { type ExpandedWorktreeRow, worktreesQueryKey } from './worktreeQueries';

// Per-repo worktree disclosure state, session-scoped, module-level, not persisted. The worktree
// lists are TanStack Query state (`worktreeQueries.ts`).
interface RepoWorktreeState {
  expanded: boolean;
  switchError: string | null;
}

export const useWorktreesStore = defineStore('worktrees', () => {
  const codeReposStore = useCodeReposStore();
  const workspaceStore = useWorkspaceStore();
  const repoLinksStore = useRepoLinksStore();

  const perRepo = createPerRepoState(
    (): RepoWorktreeState => ({ expanded: false, switchError: null }),
  );
  const byRepo = perRepo.all;
  const { stateFor } = perRepo;

  // One window-level repo hold plus repo.changed subscription per expanded row, kept exactly while
  // expanded.
  const holds = shallowReactive(
    new Map<string, { gitRepoId: string; hold: GitRepoHold; off: () => void }>(),
  );

  const expandedRows = computed<readonly ExpandedWorktreeRow[]>(() =>
    [...holds].map(([codeRepoId, { gitRepoId, hold }]) => ({
      codeRepoId,
      gitRepoId,
      ready: () => hold.ready,
    })),
  );

  function isWorktreesExpanded(codeRepoId: string): boolean {
    return byRepo.get(codeRepoId)?.expanded ?? false;
  }

  function switchError(codeRepoId: string): string | null {
    return byRepo.get(codeRepoId)?.switchError ?? null;
  }

  /** Releases this row's hold, subscription and cached list: a re-expand fetches afresh. */
  function release(codeRepoId: string): void {
    const held = holds.get(codeRepoId);
    if (!held) return;
    holds.delete(codeRepoId);
    held.off();
    held.hold.release();
    queryClient.removeQueries({ queryKey: worktreesQueryKey(held.gitRepoId) });
  }

  function toggleRepoWorktrees(codeRepoId: string): void {
    const state = stateFor(codeRepoId);
    if (state.expanded) {
      collapseRepoWorktrees(codeRepoId);
      return;
    }
    state.expanded = true;
    state.switchError = null;
    acquire(codeRepoId);
  }

  function acquire(codeRepoId: string): void {
    const record = codeReposStore.codeRepoRecord(codeRepoId);
    if (!record) return;
    const gitRepoId = record.repoId;
    // Live refresh while expanded: a worktree created from the graph's dialog appears without a
    // collapse/expand.
    const off = onGitRepoEvent('repo.changed', gitRepoId, (event) => {
      if (event.kind !== 'refsChanged') return;
      void queryClient.invalidateQueries({ queryKey: worktreesQueryKey(gitRepoId) });
    });
    holds.set(codeRepoId, { gitRepoId, hold: holdGitRepo(gitRepoId), off });
  }

  function collapseRepoWorktrees(codeRepoId: string): void {
    release(codeRepoId);
    perRepo.drop(codeRepoId);
  }

  /**
   * A worktree row's click. Takes the entry to write the click-time parent hint; otherwise the
   * fresh row flashes at top level until RepoWorktreeLinks answers.
   */
  async function switchToWorktree(codeRepoId: string, wt: WorktreeEntry): Promise<void> {
    const state = stateFor(codeRepoId);
    state.switchError = null;
    try {
      await codeReposStore.openRepoAtPath(wt.path);
      if (wt.isMain) return; // clicking the main worktree imports the *anchor*, which has no parent
      const record = codeReposStore.codeRepoRecordForPath(wt.path);
      if (record) {
        repoLinksStore.noteWorktreeLink(
          record.id,
          repoLinksStore.worktreeParentId(codeRepoId) || codeRepoId,
        );
      }
    } catch (err) {
      state.switchError = errorText(err);
    }
  }

  // Eviction without inverting an import: state/workspace.ts must not import this module, so both
  // closures are watched here.

  // A closed workspace collapses its row. `openRepos` is reassigned wholesale, so a plain watch
  // sees the pre-close membership as `previous`.
  watch(
    () => workspaceStore.openRepos,
    (openRepos, previous) => {
      if (!previous) return;
      for (const id of previous) if (!openRepos.includes(id)) collapseRepoWorktrees(id);
    },
  );

  // removeCodeRepo reassigns `records` wholesale; a removed repository must not keep an entry or
  // hold here (the watch above covers only the open case).
  watch(
    () => codeReposStore.records,
    (records) => {
      const live = new Set(records.map((r) => r.id));
      for (const id of [...byRepo.keys()]) if (!live.has(id)) collapseRepoWorktrees(id);
    },
  );

  return {
    isWorktreesExpanded,
    expandedRows,
    switchError,
    toggleRepoWorktrees,
    collapseRepoWorktrees,
    switchToWorktree,
  };
});

export { worktreeLabel };
