import type { TerminalTabState } from '@shared/domain/tabs';
import { newUuid } from '@shared/ids';
import { createTabsStore } from '@workbench/state/createTabsStore';
import { useTabSelectionStore } from '@workbench/state/tabSelection';
import { control } from '../bridge/control';
import { studioTabsExtension, studioTabsHooks } from '../studio/state/studioTabs';
import { restoreLegacyVariableTabs } from '../studio/state/tabKinds';
import { useOpenedFilesWindowStore } from './openedFilesWindow';
import {
  defaultRepoGraphTabState,
  type LocalFileTabState,
  type RepoFileTabState,
  type RepoGraphTabState,
  STUDIO_TAB_KIND_MODE,
  type StudioTabKind,
  type TabRecord,
} from './tabDomain';
import { TAB_KINDS } from './tabKinds';
import {
  FILES_WORKSPACE,
  GENERAL_WORKSPACE,
  isRepoWorkspace,
  useWorkspaceStore,
  visibleWorkspace,
  type WorkspaceKey,
} from './workspace';

// Store skeleton lives in packages/workbench createTabsStore.ts. This file holds workspace-key
// mapping, persistence rule (a terminal tab is never saved), `openRepos` derivation and repo
// extras.

// A tab's workspace: its `workspaceId`, else its module for a database or API kind, else the shared
// slot; the files window uses FILES_WORKSPACE.
function workspaceKeyOf(tab: Pick<TabRecord, 'kind' | 'workspaceId'>): WorkspaceKey {
  if (useOpenedFilesWindowStore().active) return FILES_WORKSPACE;
  return tab.workspaceId ?? studioKindWorkspace(tab.kind) ?? GENERAL_WORKSPACE;
}

// Database and API kinds live in their module's workspace, never a repo's.
function studioKindWorkspace(kind: TabRecord['kind']): WorkspaceKey | null {
  return kind in STUDIO_TAB_KIND_MODE ? STUDIO_TAB_KIND_MODE[kind as StudioTabKind] : null;
}

export interface OpenTabResult {
  id: string;
  reused: boolean;
}

/** The main workbench strip's multi-select scope (`TabStripHost.selectionScope`). */
export const WORKBENCH_TAB_SCOPE = 'workbench';

export const useTabsStore = createTabsStore({
  kinds: TAB_KINDS,
  workspaceKeyOf,
  // Delegates through the prototype, not a spread copy, so a later swap of a `control` method still
  // reaches the store.
  control: Object.assign(Object.create(control) as typeof control, {
    tabsList: async () => restoreLegacyVariableTabs(await control.tabsList()),
  }),
  // No explicit workspaceId: a database or API kind opens in its module, anything else in the
  // shared unscoped slot.
  fallbackWorkspaceKey: (kind) =>
    useOpenedFilesWindowStore().active
      ? FILES_WORKSPACE
      : (studioKindWorkspace(kind) ?? GENERAL_WORKSPACE),
  // The module workspaces always exist, even at zero tabs.
  seedWorkspaceKeys: ['studio', 'api'],
  ...studioTabsHooks,
  onHydrated(tabs) {
    if (useOpenedFilesWindowStore().active) return;
    const openRepos: string[] = [];
    for (const t of tabs) {
      const key = workspaceKeyOf(t);
      if (!isRepoWorkspace(key)) continue;
      if (!openRepos.includes(key)) openRepos.push(key);
    }
    useWorkspaceStore().openRepos = openRepos;
  },
  extend(actions) {
    // Plain push that never activates, unlike openTab, so ensureWorkspaceShell decides: shell
    // creation must never steal a restored session's active tab.
    function createPinnedRepoGraphTab(workspaceId: string): TabRecord {
      const id = newUuid();
      const record = {
        id,
        connectionId: null,
        // `path` is a required column and an empty one aborts the whole window's tab save, so the
        // workspace key is this tab's identity.
        path: workspaceId,
        kind: 'repo-graph',
        state: defaultRepoGraphTabState(),
        order: actions.tabs.value.length,
        active: false,
        workspaceId,
      } as unknown as TabRecord;
      actions.tabs.value.push(record);
      actions.saveNow();
      return record;
    }

    // Closes every tab of workspace `key`, pinned included: bypasses closeTab's pin guard, since
    // discarding a whole workspace differs from closing one tab.
    function closeWorkspaceTabsAction(key: WorkspaceKey): void {
      const ids = actions.tabs.value.filter((t) => workspaceKeyOf(t) === key).map((t) => t.id);
      for (const id of ids) actions.dropAllPagesForTab(id);
      actions.tabs.value = actions.tabs.value.filter((t) => workspaceKeyOf(t) !== key);
      delete actions.activeIdByWorkspace.value[key];
      delete actions.previewIdsByWorkspace.value[key];
      actions.saveNow();
    }

    // revealLine is re-patched on scroll; skipUnchanged since Monaco's scroll events outnumber real
    // line changes.
    function patchRepoFileTabState(id: string, patch: Partial<RepoFileTabState>): void {
      actions.patchTabState(id, 'repo-file', patch, { skipUnchanged: true });
    }

    function patchLocalFileTabState(id: string, patch: Partial<LocalFileTabState>): void {
      actions.patchTabState(id, 'local-file', patch, { skipUnchanged: true });
    }

    function patchTerminalTabState(id: string, patch: Partial<TerminalTabState>): void {
      actions.patchTabState(id, 'terminal', patch, { skipUnchanged: true });
    }

    // git-ui re-serializes its whole PersistedViewState on nearly every interaction, so a
    // reference-unchanged value skips the save.
    function patchRepoGraphTabState(id: string, patch: Partial<RepoGraphTabState>): void {
      actions.patchTabState(id, 'repo-graph', patch, { skipUnchanged: true });
    }

    // Next/Previous/Close Tab scope to the workspace whose strip is on screen via
    // `visibleWorkspace()`; `useWorkspaceStore().active` is git-only and would keep stepping Git
    // tabs.
    function activateNextTab(): void {
      actions.stepTab(visibleWorkspace(), 1);
    }

    function activatePrevTab(): void {
      actions.stepTab(visibleWorkspace(), -1);
    }

    // With the active tab in a selection of two or more, closes the selection.
    function closeActiveTab(): void {
      const id = actions.activeIdByWorkspace.value[visibleWorkspace()];
      if (!id) return;
      const selection = useTabSelectionStore();
      if (selection.isMulti(WORKBENCH_TAB_SCOPE, id)) {
        void actions.closeTabs(selection.selected(WORKBENCH_TAB_SCOPE));
      } else void actions.closeTab(id);
    }

    return {
      ...studioTabsExtension(actions),
      createPinnedRepoGraphTab,
      closeWorkspaceTabs: closeWorkspaceTabsAction,
      patchRepoFileTabState,
      patchLocalFileTabState,
      patchRepoGraphTabState,
      patchTerminalTabState,
      activateNextTab,
      activatePrevTab,
      closeActiveTab,
    };
  },
});

/** Every tab in workspace `key`: pinned-kind tabs first in existing order, then the rest. */
export function tabsForWorkspace(key: WorkspaceKey): TabRecord[] {
  return useTabsStore().tabsForWorkspace(key);
}

// Exported for state/wiring.ts's repo workspace close effect.
export function closeWorkspaceTabs(key: WorkspaceKey): void {
  useTabsStore().closeWorkspaceTabs(key);
}
