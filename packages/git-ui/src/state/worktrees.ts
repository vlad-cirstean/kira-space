import type {
  ResultOf,
  WorktreeAddPreflight,
  WorktreeEntry,
  WorktreeRemovePreflight,
} from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { RepoScopedReload } from './repoScopedReload.ts';

/** Pre-fill for `WorktreeDialog.vue`'s create phase; every field optional. */
export interface WorktreeCreateSeed {
  readonly mode?: 'existingBranch' | 'newBranch' | 'detach';
  readonly branch?: string;
  readonly startPoint?: string;
}

/** Worktree list state, reloaded on the same `repo.changed` signal as `RefsState`. */
export class WorktreeState {
  readonly entries: ShallowRef<readonly WorktreeEntry[]> = shallowRef([]);

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  /** Only the latest issued `reload()` applies; quick `refsChanged` events can reply out of
   * order. */
  readonly #reloadRequest = createLatestRequest<ResultOf<'worktree.list'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.#repo = new RepoScopedReload(bridge, 'gitWorktrees', {
      kind: 'refsChanged',
      onChanged: () => this.#repo.fireAndForget(() => this.reload()),
    });
  }

  /** Loads at once; a freshly opened repo emits no `repo.changed`. */
  setRepoId(repoId: string | undefined): void {
    this.#repo.setRepoId(repoId);
    if (repoId === undefined) {
      this.entries.value = [];
      return;
    }
    this.#repo.fireAndForget(() => this.reload());
  }

  async reload(): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    // A stale reply must not overwrite the newer repo's state.
    const outcome = await this.#reloadRequest.run(
      (signal) => this.#bridge.request('worktree.list', { repoId }, signal),
      () => this.#repo.isCurrent(repoId),
    );
    if (outcome.status === 'error') throw new Error(outcome.message);
    if (outcome.status !== 'ok') return;
    this.entries.value = outcome.value.worktrees;
  }

  /** Live preflight for `WorktreeDialog.vue`; a read, never gated by `busy`. */
  async previewAdd(params: {
    readonly path: string;
    readonly mode: 'existingBranch' | 'newBranch' | 'detach';
    readonly branch?: string;
    readonly startPoint?: string;
  }): Promise<WorktreeAddPreflight | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return undefined;
    return this.#bridge.request('preflight.worktreeAdd', { repoId, ...params });
  }

  /** Remove's confirm-step read: blocker/dirty verdict and the confirmation token, before
   * `op.run`. */
  async previewRemove(path: string): Promise<WorktreeRemovePreflight | undefined> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return undefined;
    return this.#bridge.request('preflight.worktreeRemove', { repoId, path });
  }

  dispose(): void {
    this.#repo.dispose();
    this.#reloadRequest.abort();
  }
}
