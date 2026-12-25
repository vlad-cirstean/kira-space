/**
 * Window-level repo holds: one refcounted entry per repoId, so only the last release sends
 * `repo.close`; a failed open drops its entry.
 */
import type { ResultOf } from '@kira/git-ipc';
import { tryOnScopeDispose } from '@vueuse/core';
import { logError } from '@workbench/bridge/log';
import { watch } from 'vue';
import { callBound } from './boundGit';

export interface GitRepoHold {
  /** Bound repo.open's result; rejects when the open failed. */
  readonly ready: Promise<ResultOf<'repo.open'>>;
  /** Idempotent; the last release sends `repo.close`. */
  release(): void;
}

interface Entry {
  count: number;
  readonly ready: Promise<ResultOf<'repo.open'>>;
}

const inflight = new Set<() => void>();
const entries = new Map<string, Entry>();
const queues = new Map<string, Promise<unknown>>();

function enqueue<T>(path: string, fn: () => Promise<T>): Promise<T> {
  const run = (queues.get(path) ?? Promise.resolve()).then(fn);
  const tail = run.then(
    () => undefined,
    () => undefined,
  );
  queues.set(path, tail);
  void tail.then(() => {
    if (queues.get(path) === tail) queues.delete(path);
  });
  return run;
}

/**
 * Hold scoped to a composable or component; follows `path`, releases on dispose. `ready` rethrows a
 * failed open and retakes the hold.
 */
export function useGitRepoHold(path: () => string): { ready: () => Promise<unknown> } {
  let hold: GitRepoHold | undefined;
  const swap = (next: string) => {
    hold?.release();
    hold = next === '' ? undefined : holdGitRepo(next);
  };
  watch(path, swap, { immediate: true });
  tryOnScopeDispose(() => {
    hold?.release();
    hold = undefined;
  });
  return {
    ready: async () => {
      const current = hold;
      if (!current) return;
      try {
        return await current.ready;
      } catch (err) {
        if (hold === current) swap(path());
        throw err;
      }
    },
  };
}

/** Holds `path` for the duration of `fn`. */
export async function withGitRepoHold<T>(path: string, fn: () => Promise<T>): Promise<T> {
  const hold = holdGitRepo(path);
  try {
    await hold.ready;
    return await fn();
  } finally {
    hold.release();
  }
}

export function holdGitRepo(path: string): GitRepoHold {
  let entry = entries.get(path);
  if (!entry) {
    const fresh: Entry = {
      count: 0,
      ready: enqueue(
        path,
        () =>
          callBound('repo.open', { path }, undefined, inflight) as Promise<ResultOf<'repo.open'>>,
      ),
    };
    // A failed open, or one that found no repository, is not shared: the next hold asks again.
    const forget = () => {
      if (entries.get(path) === fresh) entries.delete(path);
    };
    fresh.ready.then(
      (opened: ResultOf<'repo.open'> | null) => {
        if (opened && opened.kind !== 'ok') forget();
      },
      (err: unknown) => {
        forget();
        logError('repoHolds', 'repo.open failed', err);
      },
    );
    entries.set(path, fresh);
    entry = fresh;
  }
  const held = entry;
  held.count++;
  let released = false;
  return {
    ready: held.ready,
    release() {
      if (released) return;
      released = true;
      held.count--;
      if (held.count > 0) return;
      if (entries.get(path) === held) entries.delete(path);
      void enqueue(path, async () => {
        // A test double may answer null.
        const opened = (await held.ready) as ResultOf<'repo.open'> | null;
        const repoId = opened?.kind === 'ok' ? opened.repo.repoId : undefined;
        if (repoId) await callBound('repo.close', { repoId }, undefined, inflight);
      }).catch(() => {
        // Best effort: window close releases any hold missed.
      });
    },
  };
}
