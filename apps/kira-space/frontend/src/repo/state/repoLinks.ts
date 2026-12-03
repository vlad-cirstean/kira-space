import type { PaletteColor } from '@shared/domain/color';
import { defineStore } from 'pinia';
import { reactive, watch } from 'vue';
import { control } from '../../bridge/control';
import { useCodeReposStore } from '../../state/coderepos';

export const useRepoLinksStore = defineStore('repoLinks', () => {
  const codeReposStore = useCodeReposStore();

  // Every imported repo's worktree anchor, session-scoped like repoHeads.ts. '' means top-level;
  // else the parent row's code_repos id.
  const byRepoId = reactive(new Map<string, string>());

  function worktreeParentId(codeRepoId: string): string {
    return byRepoId.get(codeRepoId) ?? '';
  }

  /**
   * Display colour: a linked worktree follows its anchor, so one repo reads one colour everywhere.
   */
  function repoColorOf(codeRepoId: string | null | undefined): PaletteColor {
    if (!codeRepoId) return 'none';
    return codeReposStore.colorOf(worktreeParentId(codeRepoId) || codeRepoId);
  }

  /**
   * One batched `RepoWorktreeLinks` call for every row; an unreadable row returns `parentId: ''`,
   * the safe default.
   */
  async function refreshRepoWorktreeLinks(): Promise<void> {
    const rows = await control.codeWorkspaceRepoWorktreeLinks();
    for (const row of rows) byRepoId.set(row.id, row.parentId);
  }

  /**
   * Click-time hint: a fresh worktree lacks `parentId` until the next refresh and would flash as a
   * top-level duplicate.
   */
  function noteWorktreeLink(childId: string, parentId: string): void {
    byRepoId.set(childId, parentId);
  }

  // Import, remove or switch changes the row set: new rows must not flash as duplicates, removed
  // ones must not linger.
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
