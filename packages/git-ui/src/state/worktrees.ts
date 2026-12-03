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

/** What a "Create worktree here…" row action pre-fills `WorktreeDialog.vue`'s create phase with. Every field optional: the toolbar/palette entry point opens with `{}` and keeps the defaults. */
export interface WorktreeCreateSeed {
  readonly mode?: 'existingBranch' | 'newBranch' | 'detach';
  readonly branch?: string;
  readonly startPoint?: string;
}

/** The worktree list as reactive state, shaped like `StashState`/`RefsState` and reloaded on the same `repo.changed` signal (`refsChanged`, the `commonDir/worktrees` fix included), never a bespoke one. Never cached across a `reload()`: the class holds only the latest answer for the UI. */
export class WorktreeState {
  readonly entries: ShallowRef<readonly WorktreeEntry[]> = shallowRef([]);

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  /** A `refsChanged` event fired twice in quick succession can reply out of order — only the
   *  latest issued `reload()` is ever allowed to apply. */
  readonly #reloadRequest = createLatestRequest<ResultOf<'worktree.list'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.#repo = new RepoScopedReload(bridge, 'gitWorktrees', {
      kind: 'refsChanged',
      onChanged: () => this.#repo.fireAndForget(() => this.reload()),
    });
  }

  /** Called once per repo open/close, like `RefsState.setRepoId`: loads the worktree list at once, since a freshly opened repo emits no `repo.changed`. */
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
    // A repo switch (or close) during this request must not let a stale reply overwrite the newer repo's state (the guard `RefsState.reload` makes); two `refsChanged` events in quick succession must not land the older one last.
    const outcome = await this.#reloadRequest.run(
      (signal) => this.#bridge.request('worktree.list', { repoId }, signal),
      () => this.#repo.isCurrent(repoId),
    );
    if (outcome.status === 'error') throw new Error(outcome.message);
    if (outcome.status !== 'ok') return;
    this.entries.value = outcome.value.worktrees;
  }

  /** `WorktreeDialog.vue`'s live preflight, re-run as the user edits path/mode/branch/start point: a read, like `previewPullStrategy`, never gated by `busy`. */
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

  /** The Remove action's own confirm-step read — shows the blocker/dirty verdict, and the
   *  exact confirmation token to type, before the destructive `op.run` call ever fires. */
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
