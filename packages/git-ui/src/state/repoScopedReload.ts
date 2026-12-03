import type { EventPayload } from '@kira/git-ipc';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import type { BridgeClient } from '../bridge/client.ts';

/**
 * Shared frame for `RefsState`/`WorktreeState`/`StashState`/`OpsState`'s `repo.changed` subscription: ignore other repos (and, for four of the five, other `kind`s), track the active repoId for `reload()`'s in-flight switch guard, and log a background reload's rejection. Each `reload()` body stays its own.
 *
 * `RepoSettingsState` is not forced through this: it listens on `repoSettings.changed` (no `kind`) and needs a bare generation counter, since a `set()` must never be dropped as superseded.
 */
export class RepoScopedReload {
  #repoId: string | undefined;
  readonly #logName: string;
  readonly #unsubscribe: () => void;

  constructor(
    bridge: BridgeClient,
    logName: string,
    opts: {
      /** Omitted: react to every `repo.changed` for this repo (`OpsState`: a ref write or a worktree/index touch both
       *  move its data). Set: react only to that kind. */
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
