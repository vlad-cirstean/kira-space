/**
 * Where `blameLine.ts`'s controller gets one line's blame from. Two backends, one controller (one
 * copy of the debounce, cache, dedupe and abort rules):
 *  - `git`: the bound `blame.line` against a held repo, at the working tree or at `rev`
 *    (`RepoFileView.vue`, `useDiffEditor.ts`).
 *  - `task`: `AdeTaskService.TaskFileBlame`, a task branch's worktree addressed by branch id and a
 *    relative path (`useDiffEditor.ts` for an uncommitted task file, `AdeFileViewer.vue`).
 * Callers pass a spec, never a source: a re-attach (`RepoFileView`'s `restoreBlame`) must build a
 * fresh source after `dispose()` released the old one.
 */
import type { ResultOf } from '@kira/git-ipc';
import { control } from '../../bridge/control';
import { gitCall, onGitRepoEvent } from '../../repo/git/gitCall';
import { holdGitRepo } from '../../repo/git/repoHolds';

export type BlameResult = ResultOf<'blame.line'>;

export interface BlameSource {
  /** Settles before the first request; a rejection paints `none` without caching. */
  readonly ready: Promise<unknown>;
  line(line: number, signal: AbortSignal): Promise<BlameResult>;
  /** Fires when blame may have moved; returns the unsubscribe. */
  onStale(cb: () => void): () => void;
  dispose(): void;
}

export type BlameSourceSpec =
  | { kind: 'git'; gitRepoId: string; path: string; rev?: string }
  | {
      kind: 'task';
      branchId: string;
      path: string;
      /** A commit in the task's linked worktree moves the shared refs; with the repo id the source
       *  re-resolves on `repo.changed`. Absent: no staleness signal. */
      gitRepoId?: string;
    };

/** `repo.changed` for one repo, minus host data that cannot change blame. */
function onRepoStale(gitRepoId: string, cb: () => void): () => void {
  return onGitRepoEvent('repo.changed', gitRepoId, (event) => {
    if (event.kind === 'changeRequestsChanged') return;
    cb();
  });
}

export function blameSourceFor(spec: BlameSourceSpec): BlameSource {
  // `blame.line` needs the window to hold the repo; the hold lives as long as this source.
  const hold = spec.gitRepoId ? holdGitRepo(spec.gitRepoId) : undefined;
  if (spec.kind === 'git') {
    const { gitRepoId, path, rev } = spec;
    return {
      ready: hold?.ready ?? Promise.resolve(),
      line: (line, signal) =>
        gitCall('blame.line', { repoId: gitRepoId, path, line, ...(rev ? { rev } : {}) }, signal),
      onStale: (cb) => onRepoStale(gitRepoId, cb),
      dispose: () => hold?.release(),
    };
  }
  const { branchId, path, gitRepoId } = spec;
  return {
    ready: Promise.resolve(),
    // The bound promise has no abort: a result landing after the cursor moved is cached, not painted.
    line: (line) => control.adeTaskFileBlame(branchId, path, line),
    onStale: (cb) => (gitRepoId ? onRepoStale(gitRepoId, cb) : () => {}),
    dispose: () => hold?.release(),
  };
}
