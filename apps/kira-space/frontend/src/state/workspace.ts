import type { AppMode } from '@shared/domain/mode';
import { t } from '@theme/i18n';
import { usePersistedState } from '@workbench/behaviour/persisted';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { windowKey } from '@workbench/lib/window';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { useModeStore } from './mode';
import { useOpenedFilesWindowStore } from './openedFilesWindow';

// Open and close effects owned by modules that import this one (repo tabs, tabs, git transport).
// Injected by state/wiring.ts so this store imports none of them.
interface RepoWorkspaceEffects {
  ensureShell(repoId: string): void;
  closeTabs(repoId: string): void;
  release(repoId: string): void;
}
let effects: RepoWorkspaceEffects | null = null;

export function wireRepoWorkspaceEffects(e: RepoWorkspaceEffects): void {
  effects = e;
}

function repoWorkspaceEffects(): RepoWorkspaceEffects {
  if (!effects) throw new Error('workspace: wireRepoWorkspaceEffects was never called');
  return effects;
}

// Pinia store for one workspace kind, a repository: a WorkspaceKey is a bare code_repos id.
export type WorkspaceKey = string;

// The one non-repo slot: an unscoped terminal tab, and before any repository opened.
export const GENERAL_WORKSPACE = '__general__';

// The files window's one tab partition; never a real code_repos id.
export const FILES_WORKSPACE = '__files__';

// Module ids that double as workspace keys.
const MODE_KEYS: Record<AppMode, true> = {
  ade: true,
  automations: true,
  git: true,
  studio: true,
  api: true,
  docker: true,
};

/** True for a repository's workspace only. */
export function isRepoWorkspace(key: WorkspaceKey): boolean {
  return key !== GENERAL_WORKSPACE && key !== FILES_WORKSPACE && !(key in MODE_KEYS);
}

/**
 * Identity, since every WorkspaceKey is a repo id or GENERAL_WORKSPACE.
 */
export function repoWorkspaceKey(repoId: string): WorkspaceKey {
  return repoId;
}

/** Identity, GENERAL_WORKSPACE aside: `null` for "not a repo workspace". */
export function repoIdOfWorkspace(key: WorkspaceKey): string | null {
  return key === GENERAL_WORKSPACE ? null : key;
}

/** `repoIdOfWorkspace` of a tab's `workspaceId`; `null` without one. */
export function repoIdOfTab(tab: { workspaceId: string | null }): string | null {
  return tab.workspaceId ? repoIdOfWorkspace(tab.workspaceId as WorkspaceKey) : null;
}

/**
 * The "no repository" message for repo views' error and empty states.
 */
export const noRepositoryMessage = (): string => t('space.repo.view.noRepoTab.error');

// Active workspace, the Git panel's switcher (`openRepos`) and per-window `lastRepoKey`.
// `state.active` is git-only: a module key never reaches it; `visibleWorkspace()` reads across both
// stores.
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

  // Adds repoId to the switcher, ensures its graph tab, starts its index (fire-and-forget),
  // activates it and enters `git` mode; `activateWorkspace` does not.
  function openRepoWorkspace(repoId: string): void {
    if (!state.openRepos.includes(repoId)) {
      state.openRepos = [...state.openRepos, repoId];
    }
    repoWorkspaceEffects().ensureShell(repoId);
    // Bookkeeping for the next launch.
    fireAndForget(control.codeWorkspaceOpenWorkspace(repoId), 'workspace');
    activateWorkspace(repoId);
    useModeStore().setMode('git');
  }

  // A review window shows diff tabs only: no pinned graph tab, no mode change.
  function openReviewWorkspace(repoId: string): void {
    if (!state.openRepos.includes(repoId)) {
      state.openRepos = [...state.openRepos, repoId];
    }
    // Bookkeeping for the next launch.
    fireAndForget(control.codeWorkspaceOpenWorkspace(repoId), 'workspace');
    activateWorkspace(repoId);
  }

  // Closes all of repoId's tabs, drops it from the switcher, stops its index/watcher and drops
  // caches.
  function closeRepoWorkspace(repoId: string): void {
    const fx = repoWorkspaceEffects();
    fx.closeTabs(repoId);
    state.openRepos = state.openRepos.filter((id) => id !== repoId);
    // Bookkeeping for the next launch.
    fireAndForget(control.codeWorkspaceCloseWorkspace(repoId), 'workspace');
    // The pinned graph tab's transport is cached per repo workspace, independent of mount; closing
    // the workspace ends it.
    fx.release(repoId);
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

// Workspace whose tabs the strip shows: the active repo or GENERAL_WORKSPACE in the Git module,
// else the active module's id (`ade` opens no tab).
export function visibleWorkspace(): WorkspaceKey {
  if (useOpenedFilesWindowStore().active) return FILES_WORKSPACE;
  const modeStore = useModeStore();
  if (modeStore.active === 'git') return useWorkspaceStore().active;
  return modeStore.active;
}
