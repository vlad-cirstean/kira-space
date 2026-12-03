/**
 * Blame source for `blameLine.ts`: `git` or `task`. Callers pass a spec; re-attach needs a fresh
 * source after `dispose()`.
 */
import type { ResultOf } from '@kira/git-ipc';
import { control } from '../../bridge/control';
import { gitCall, onGitRepoEvent } from '../../repo/git/gitCall';
import { holdGitRepo } from '../../repo/git/repoHolds';

export type BlameResult = ResultOf<'blame.line'>;

export interface BlameSource {
  readonly ready: Promise<unknown>;
  line(line: number, signal: AbortSignal): Promise<BlameResult>;
  onStale(cb: () => void): () => void;
  dispose(): void;
}

export type BlameSourceSpec =
  | { kind: 'git'; gitRepoId: string; path: string; rev?: string }
  | {
      kind: 'task';
      branchId: string;
      path: string;
      /**
       * A commit in the task's linked worktree moves shared refs; with the repo id the source
       * re-resolves on `repo.changed`. Absent: no staleness signal.
       */
      gitRepoId?: string;
    };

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
    // The bound promise has no abort: a result landing after the cursor moved is cached, not
    // painted.
    line: (line) => control.adeTaskFileBlame(branchId, path, line),
    onStale: (cb) => (gitRepoId ? onRepoStale(gitRepoId, cb) : () => {}),
    dispose: () => hold?.release(),
  };
}
