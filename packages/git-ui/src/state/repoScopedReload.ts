import type { EventPayload } from '@kira/git-ipc';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import type { BridgeClient } from '../bridge/client.ts';

/**
 * `RefsState`/`WorktreeState`/`StashState`/`OpsState` share one frame around their `repo.changed`
 * subscription: ignore an event for any other repo (and, for four of the five, any `kind` but the
 * one that invalidates this class's data), track the active repoId for `reload()`'s in-flight
 * repo-switch guard, and log a background reload's rejection under this class's scope. Each class's
 * `reload()` body (bridge method, result application, `createLatestRequest` tracker) stays its own.
 *
 * `RepoSettingsState` listens on a different event (`repoSettings.changed`, no `kind` field) and
 * needs a bare generation counter instead of latest-request-wins (a `set()` must never be dropped as
 * "superseded" the way a background reload can be): a different shape, not forced through this class.
 */
export class RepoScopedReload {
  #repoId: string | undefined;
  readonly #logName: string;
  readonly #unsubscribe: () => void;

  constructor(
    bridge: BridgeClient,
    logName: string,
    opts: {
      /** Omitted: react to every `repo.changed` event for this repo (`OpsState`'s own shape — a
       *  ref write OR a worktree/index touch can both move its data). Set: react only to that
       *  event kind (`RefsState`/`WorktreeState`/`StashState`'s own shape). */
      kind?: EventPayload<'repo.changed'>['kind'];
      onChanged: () => void;
    },
  ) {
    this.#logName = logName;
    this.#unsubscribe = bridge.on('repo.changed', (event) => {
      if (this.#repoId !== event.repoId) return;
      if (opts.kind !== undefined && event.kind !== opts.kind) return;
      // Host-side data only; nothing a repo-scoped git reload reads.
      if (opts.kind === undefined && event.kind === 'changeRequestsChanged') return;
      opts.onChanged();
    });
  }

  get repoId(): string | undefined {
    return this.#repoId;
  }

  /** Whether `repoId` is still the one this class is tracking — the same "does this answer still
   *  apply" check every `reload()`'s own `isStillCurrent` closure makes. */
  isCurrent(repoId: string): boolean {
    return this.#repoId === repoId;
  }

  /** Called once per repo open/close, before the caller's own reset/reload-or-clear body runs. */
  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
  }

  /** Runs a background reload; a rejection logs under this class's scope. */
  fireAndForget(fn: () => Promise<void>): void {
    fireAndForget(fn(), this.#logName);
  }

  dispose(): void {
    this.#unsubscribe();
  }
}
