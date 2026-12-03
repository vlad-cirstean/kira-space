import type { PaletteColor } from '@shared/domain/color';
import { canonicalPath } from '@shared/domain/path';
import type { RepoSummary } from '@shared/domain/repo';
import { t } from '@theme/i18n';
import { moveId } from '@workbench/behaviour/sortableReorder';
import { useConfirmDialogStore } from '@workbench/state/confirmDialog';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { reposKey } from '../repo/state/reposQueries';
import { useWorkspaceStore } from './workspace';

// Repo list store: hydrate, import, rename, reorder, remove. A repository is a path, not a live
// session: no connect lifecycle or secrets.
export const useCodeReposStore = defineStore('codeRepos', () => {
  const state = reactive({
    records: [] as RepoSummary[],
  });
  // The outer useCodeReposStore(pinia) call in bootstrap() sets the active Pinia before this setup
  // runs, so this nested call resolves to it.
  const workspaceStore = useWorkspaceStore();
  const confirmDialogStore = useConfirmDialogStore();

  function codeRepoRecord(id: string | null | undefined): RepoSummary | undefined {
    if (!id) return undefined;
    return state.records.find((r) => r.id === id);
  }

  function colorOf(id: string | null | undefined): PaletteColor {
    return codeRepoRecord(id)?.color ?? 'none';
  }

  function upsertRecord(repo: RepoSummary): void {
    const idx = state.records.findIndex((r) => r.id === repo.id);
    if (idx >= 0) state.records[idx] = repo;
    else state.records = [...state.records, repo];
  }

  // A list response older than a newer request's is dropped: it could lack a repo imported since.
  let listSeq = 0;
  async function hydrateCodeRepos(): Promise<void> {
    const seq = ++listSeq;
    const list = await control.codeWorkspaceListRepos();
    if (seq !== listSeq) return;
    state.records = list;
    // Another window removed a repository: an open workspace on it would answer every call
    // E_NOT_FOUND.
    const live = new Set(state.records.map((r) => r.id));
    for (const id of [...workspaceStore.openRepos]) {
      if (!live.has(id)) workspaceStore.closeRepoWorkspace(id);
    }
  }

  let subscribed = false;
  /**
   * Boot: subscribe before the first read so a push landing mid-await is not lost. The push is
   * payload-free, so each one re-reads.
   */
  async function initCodeRepos(): Promise<void> {
    if (!subscribed) {
      subscribed = true;
      control.onAdeTaskRepos(() => {
        void hydrateCodeRepos();
      });
    }
    await hydrateCodeRepos();
  }

  /**
   * Opens the native folder picker and imports the directory; undefined when cancelled or not a
   * usable repository.
   */
  async function importRepoViaDialog(): Promise<RepoSummary | undefined> {
    const chosen = await control.filesChooseFolder('Import repository…');
    if (chosen.canceled || !chosen.path) return undefined;
    const repo = await control.codeWorkspaceImportRepo(chosen.path);
    upsertRecord(repo);
    return repo;
  }

  async function renameCodeRepo(id: string, name: string): Promise<void> {
    const repo = await control.codeWorkspaceRenameRepo(id, name);
    const idx = state.records.findIndex((r) => r.id === id);
    if (idx >= 0) state.records[idx] = repo;
  }

  async function setCodeRepoColor(id: string, color: PaletteColor): Promise<void> {
    const repo = await control.codeWorkspaceSetRepoColor(id, color);
    const idx = state.records.findIndex((r) => r.id === id);
    if (idx >= 0) state.records[idx] = repo;
  }

  async function setCodeRepoHidden(id: string, hidden: boolean): Promise<void> {
    upsertRecord(await control.codeWorkspaceSetRepoHidden(id, hidden));
  }

  /** Scan folder that imported the repo; undefined for a one-by-one import or unreadable config. */
  async function importFolderOf(id: string): Promise<string | undefined> {
    try {
      const { repos } = await queryClient.fetchQuery({
        queryKey: reposKey,
        queryFn: () => control.adeTaskRepos(),
      });
      const source = repos.find((r) => r.codeRepoId === id)?.source;
      return source && source !== 'added' ? source : undefined;
    } catch {
      return undefined;
    }
  }

  /**
   * Confirms, then removes. A folder-sourced repo returns on the next rescan, so the message points
   * at Hide. Resolves true when removed.
   */
  async function confirmRemoveCodeRepo(id: string, name: string): Promise<boolean> {
    const folder = await importFolderOf(id);
    const ok = await confirmDialogStore.confirm({
      title: t('space.repo.removeConfirm.title'),
      message: folder
        ? t('space.repo.removeConfirm.folderBody.body', { name, folder })
        : t('space.repo.removeConfirm.body', { name }),
      confirmLabel: t('common.action.remove.label'),
      tone: 'danger',
    });
    if (ok) await removeCodeRepo(id);
    return ok;
  }

  /**
   * Optimistic: the new order shows at once in the tab strip and Git panel; a rejected save
   * re-reads the persisted order, then rethrows.
   */
  async function reorderCodeRepos(fromId: string, toId: string): Promise<void> {
    const ids = moveId(
      state.records.map((r) => r.id),
      fromId,
      toId,
    );
    const byId = new Map(state.records.map((r) => [r.id, r]));
    state.records = ids.flatMap((id) => byId.get(id) ?? []);
    try {
      state.records = await control.codeWorkspaceReorderRepos(ids);
    } catch (err) {
      await hydrateCodeRepos();
      throw err;
    }
  }

  // Frontend half of removal (Go dropped the tab rows): in-memory tabs and caches would otherwise
  // point at a removed repository.
  async function removeCodeRepo(id: string): Promise<void> {
    await control.codeWorkspaceRemoveRepo(id);
    state.records = state.records.filter((r) => r.id !== id);
    workspaceStore.closeRepoWorkspace(id);
  }

  /**
   * Also used by switchToWorktree to resolve the record its import created.
   */
  function codeRepoRecordForPath(path: string): RepoSummary | undefined {
    const target = canonicalPath(path);
    return state.records.find(
      (r) => canonicalPath(r.root) === target || canonicalPath(r.repoId) === target,
    );
  }

  /**
   * Switch to this worktree: its own repository root, so it opens its own workspace. Imports it
   * first when no row exists.
   */
  async function openRepoAtPath(path: string): Promise<void> {
    const existing = codeRepoRecordForPath(path);
    if (existing) {
      workspaceStore.openRepoWorkspace(existing.id);
      return;
    }
    try {
      const imported = await control.codeWorkspaceImportRepo(path);
      upsertRecord(imported);
      workspaceStore.openRepoWorkspace(imported.id);
    } catch (err) {
      // Another window imported this root between the lookup and this call: re-read and use that
      // row. Anything else propagates.
      if ((err as { code?: string }).code !== 'E_ALREADY_IMPORTED') throw err;
      await hydrateCodeRepos();
      const row = codeRepoRecordForPath(path);
      if (!row) throw err;
      workspaceStore.openRepoWorkspace(row.id);
    }
  }

  return {
    ...toRefs(state),
    codeRepoRecord,
    colorOf,
    setCodeRepoColor,
    setCodeRepoHidden,
    hydrateCodeRepos,
    initCodeRepos,
    importRepoViaDialog,
    renameCodeRepo,
    reorderCodeRepos,
    removeCodeRepo,
    confirmRemoveCodeRepo,
    codeRepoRecordForPath,
    openRepoAtPath,
  };
});
