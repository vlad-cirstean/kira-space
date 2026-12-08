// Injects effects that would make a store or the tab kind registry import its own importers.
// Called first in main.ts mountShell. Stores resolve at call time, never here: mountShell runs
// before app.use(pinia).
import { useViewStateStore } from '@workbench/state/viewState';
import { reviewKeepKey } from '../repo/git/reviewSession';
import { disposeGitTransport } from '../repo/git/transport';
import { ensureWorkspaceShell } from './repoTabs';
import { closeWorkspaceTabs } from './tabs';
import { wireRepoWorkspaceEffects } from './workspace';

export function wireStores(): void {
  wireRepoWorkspaceEffects({
    ensureShell: ensureWorkspaceShell,
    closeTabs: closeWorkspaceTabs,
    release: (repoId) => {
      disposeGitTransport(repoId);
      useViewStateStore().drop(`${reviewKeepKey(repoId)}:`);
    },
  });
}
