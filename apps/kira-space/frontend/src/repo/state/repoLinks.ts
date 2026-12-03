import type { PaletteColor } from '@shared/domain/color';
import { defineStore } from 'pinia';
import { reactive, watch } from 'vue';
import { control } from '../../bridge/control';
import { useCodeReposStore } from '../../state/coderepos';

export const useRepoLinksStore = defineStore('repoLinks', () => {
  const codeReposStore = useCodeReposStore();

  // Every imported repository's worktree anchor, session-scoped and module-level, same shape as repoHeads.ts's byRepoId. '' (the default for an unknown id) means top-level; a non-empty value names the code_repos id of the row it nests under.
  const byRepoId = reactive(new Map<string, string>());

  function worktreeParentId(codeRepoId: string): string {
    return byRepoId.get(codeRepoId) ?? '';
  }

  /** Display colour of a repo: a linked worktree follows its anchor, so one repo reads one colour
   *  across the Git panel, tabs and ADE. */
  function repoColorOf(codeRepoId: string | null | undefined): PaletteColor {
    if (!codeRepoId) return 'none';
    return codeReposStore.colorOf(worktreeParentId(codeRepoId) || codeRepoId);
  }

  /** One batched `RepoWorktreeLinks` call: every row, no `ids` scoping (both callers refresh the whole list). A row it could not read comes back with `parentId: ''` (the Go side's safe default), so nothing needs special-casing here. */
  async function refreshRepoWorktreeLinks(): Promise<void> {
    const rows = await control.codeWorkspaceRepoWorktreeLinks();
    for (const row of rows) byRepoId.set(row.id, row.parentId);
  }

  /** The click-time hint. Between openRepoAtPath's import resolving and the next refreshRepoWorktreeLinks answer, a freshly-imported worktree has no parentId, so the duplicate top-level row would flash; this writes what switchToWorktree already knows.
   * The next batched call overwrites it; it is never the sole source of truth. */
  function noteWorktreeLink(childId: string, parentId: string): void {
    byRepoId.set(childId, parentId);
  }

  // An import, a remove or a worktree switch changes the row set: a new row must not flash as a duplicate, and a removed one must not linger in the map.
  watch(
    () => codeReposStore.records,
    (records) => {
      const live = new Set(records.map((r) => r.id));
      for (const id of [...byRepoId.keys()]) if (!live.has(id)) byRepoId.delete(id);
      void refreshRepoWorktreeLinks();
    },
  );

  return { worktreeParentId, repoColorOf, refreshRepoWorktreeLinks, noteWorktreeLink };
});
