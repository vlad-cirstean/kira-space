import type { AppMode } from '@shared/domain/mode';
import { t } from '@theme/i18n';
import { usePersistedState } from '@workbench/behaviour/persisted';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { windowKey } from '@workbench/lib/window';
import { useViewStateStore } from '@workbench/state/viewState';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { reviewKeepKey } from '../repo/git/reviewSession';
import { disposeGitTransport } from '../repo/git/transport';
import { useModeStore } from './mode';
import { useOpenedFilesWindowStore } from './openedFilesWindow';
import { ensureWorkspaceShell } from './repoTabs';
import { closeWorkspaceTabs } from './tabs';

// Pinia store for an app with one workspace kind, a repository: a WorkspaceKey is a bare
// code_repos id, so the prefix/parse pair (repoWorkspaceKey/repoIdOfWorkspace) is identity, kept
// for callers written against the prefixed type.
export type WorkspaceKey = string;

// The one non-repo slot: an unscoped terminal tab (no repo in scope) and the moment before any
// repository was opened. Never a code_repos id (a UUID never matches this literal).
export const GENERAL_WORKSPACE = '__general__';

// The files window's one tab partition: repo and loose file tabs share a strip. Never a real
// code_repos id, same reasoning as GENERAL_WORKSPACE.
export const FILES_WORKSPACE = '__files__';

// The module ids that double as workspace keys (a non-git module's tab strip).
const MODE_KEYS: Record<AppMode, true> = {
  ade: true,
  automations: true,
  git: true,
  studio: true,
  api: true,
  docker: true,
};

/** True for a repository's workspace: not the unscoped slot, the files window or a module's. */
export function isRepoWorkspace(key: WorkspaceKey): boolean {
  return key !== GENERAL_WORKSPACE && key !== FILES_WORKSPACE && !(key in MODE_KEYS);
}

/** Identity — every WorkspaceKey here already is a repo id (or GENERAL_WORKSPACE). Kept as a named
 *  function so call sites written against the old `repo:${id}`-prefixed type need no edit. */
export function repoWorkspaceKey(repoId: string): WorkspaceKey {
  return repoId;
}

/** Identity, GENERAL_WORKSPACE aside — mirrors the old parser's `null` for "not a repo workspace". */
export function repoIdOfWorkspace(key: WorkspaceKey): string | null {
  return key === GENERAL_WORKSPACE ? null : key;
}

/** `repoIdOfWorkspace` applied to a tab's `workspaceId`; `null` for a tab with no workspace. */
export function repoIdOfTab(tab: { workspaceId: string | null }): string | null {
  return tab.workspaceId ? repoIdOfWorkspace(tab.workspaceId as WorkspaceKey) : null;
}

/** The "no repository" message for repo views' error/empty states; accompanies a null from
 *  `repoIdOfTab`. */
export const noRepositoryMessage = (): string => t('space.repo.view.noRepoTab.error');

// The active workspace, the Git panel's repo switcher (`openRepos`), and the last active repo
// (`lastRepoKey`, persisted per window so a relaunch reopens on it). `state.active` is git-only: a
// module key (`terminal`/`ade`) never reaches it, `repoIdOfWorkspace`, `GitPanel` or `lastRepoKey`.
// `visibleWorkspace()` is the one function reading across both stores.
export const useWorkspaceStore = defineStore('workspace', () => {
  const state = reactive({
    active: GENERAL_WORKSPACE as WorkspaceKey,
    openRepos: [] as string[], // code_repos.id, in switcher order
  });
  const lastRepoKey = usePersistedState<WorkspaceKey | null>(
    `kira.space.lastRepo.${windowKey}`,
    null,
  );

  function activateWorkspace(key: WorkspaceKey): void {
    state.active = key;
    if (key !== GENERAL_WORKSPACE) lastRepoKey.value = key;
  }

  // Adds repoId to the switcher (no-op if open), ensures its pinned graph tab, starts its index
  // (fire-and-forget: a failed index start must not block opening), then activates it. Also
  // switches the mode to `git`, so a repo opened from any path shows. `activateWorkspace` does not:
  // GitPanel and closeRepoWorkspace are git-mode UI, and boot fall-forward (main.ts) must honour
  // the mode `windowsEnsure` persisted.
  function openRepoWorkspace(repoId: string): void {
    if (!state.openRepos.includes(repoId)) {
      state.openRepos = [...state.openRepos, repoId];
    }
    ensureWorkspaceShell(repoId);
    // Bookkeeping for the next launch; the workspace state here is already authoritative.
    fireAndForget(control.codeWorkspaceOpenWorkspace(repoId), 'workspace');
    activateWorkspace(repoId);
    useModeStore().setMode('git');
  }

  // A review window shows one repo's diff tabs and nothing else: no pinned graph tab, no mode change.
  function openReviewWorkspace(repoId: string): void {
    if (!state.openRepos.includes(repoId)) {
      state.openRepos = [...state.openRepos, repoId];
    }
    // Bookkeeping for the next launch; the workspace state here is already authoritative.
    fireAndForget(control.codeWorkspaceOpenWorkspace(repoId), 'workspace');
    activateWorkspace(repoId);
  }

  // Closes all of repoId's tabs (the pinned graph tab too: closeWorkspaceTabs is the one path
  // bypassing the pin guard), drops it from the switcher, stops its index/watcher and drops its
  // file-tree/search caches (closing without deleting the repo must free them).
  // repo/state/quickOpen.ts imports this module and evicts on `openRepos` itself, keeping the
  // import direction one-way.
  function closeRepoWorkspace(repoId: string): void {
    closeWorkspaceTabs(repoId);
    state.openRepos = state.openRepos.filter((id) => id !== repoId);
    // Bookkeeping for the next launch; the workspace state here is already authoritative.
    fireAndForget(control.codeWorkspaceCloseWorkspace(repoId), 'workspace');
    // The pinned graph tab's transport is cached per repo workspace, independent of tab
    // mount/unmount; closing the workspace ends it. No-op when never mounted.
    disposeGitTransport(repoId);
    useViewStateStore().drop(`${reviewKeepKey(repoId)}:`);
    if (lastRepoKey.value === repoId) lastRepoKey.value = null;
    if (state.active === repoId) activateWorkspace(GENERAL_WORKSPACE);
  }

  return {
    ...toRefs(state),
    lastRepoKey,
    activateWorkspace,
    openRepoWorkspace,
    openReviewWorkspace,
    closeRepoWorkspace,
  };
});

// Workspace whose tabs the strip shows: the active repo (or GENERAL_WORKSPACE) in the Git module,
// else the active module's id. A module tab carries that id as `workspaceId` (state/terminalTabs.ts)
// and `ade` opens no tab. `host.ts`'s `activeWorkspace` and `state/tabs.ts`'s stepping read this.
export function visibleWorkspace(): WorkspaceKey {
  if (useOpenedFilesWindowStore().active) return FILES_WORKSPACE;
  const modeStore = useModeStore();
  if (modeStore.active === 'git') return useWorkspaceStore().active;
  return modeStore.active;
}
