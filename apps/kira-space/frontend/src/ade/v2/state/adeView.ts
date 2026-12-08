import { useModeStore } from '../../../state/mode';
import { useAdeAgentsUiStore } from './adeAgentsUi';
import { type AdeView, useAdeBoardUiStore } from './adeBoardUi';
import { type ReposTab, useAdeReposUiStore } from './adeReposUi';
import { useAdeWorkflowsUiStore } from './adeWorkflowsUi';

/** Opens `next` after the current page has no unsaved edits or the user discards them. */
export async function switchAdeView(next: AdeView): Promise<boolean> {
  const board = useAdeBoardUiStore();
  if (next === board.view) return true;
  const guard =
    board.view === 'workflows'
      ? useAdeWorkflowsUiStore().leave
      : board.view === 'agents'
        ? useAdeAgentsUiStore().leave
        : board.view === 'repos'
          ? useAdeReposUiStore().leave
          : null;
  if (guard && !(await guard())) return false;
  board.view = next;
  return true;
}

/** Opens the Repositories page, optionally on a repo or tab; guards unsaved edits of the page. */
export async function openAdeRepos(opts: { repoId?: string; tab?: ReposTab } = {}): Promise<void> {
  useModeStore().setMode('ade');
  if (!(await switchAdeView('repos'))) return;
  // switchAdeView skips the guard when the page is already open, so guard a file change here.
  const repos = useAdeReposUiStore();
  const nextTab = opts.tab ?? 'repos';
  const changes =
    (opts.repoId !== undefined && opts.repoId !== repos.selectedRepoId) || nextTab !== repos.tab;
  if (changes && !(await repos.leave())) return;
  if (opts.repoId) repos.selectedRepoId = opts.repoId;
  repos.tab = nextTab;
}
