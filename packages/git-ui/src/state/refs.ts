import type { HeadState, RefRow, ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type ComputedRef, computed, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { RepoScopedReload } from './repoScopedReload.ts';

/** Ref list state: loads on repo open, reloads on `repo.changed` kind `refsChanged`, derives
 * branch name, badges and worktree branches once. */
export class RefsState {
  readonly branches: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly remoteBranches: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly tags: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly head: ShallowRef<HeadState | undefined> = shallowRef(undefined);

  /** Toolbar branch label; `undefined` on a detached or unborn HEAD. */
  readonly currentBranchName: ComputedRef<string | undefined>;
  /** Refs whose object is a commit; computed once per reload. */
  readonly badgesBySha: ComputedRef<ReadonlyMap<string, readonly RefRow[]>>;
  /** Branch names checked out in another worktree; such a branch cannot be checked out. */
  readonly worktreeBranches: ComputedRef<ReadonlySet<string>>;

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  /** A `refsChanged` event fired twice in quick succession can reply out of order — only the
   *  latest issued `reload()` is ever allowed to apply. */
  readonly #reloadRequest = createLatestRequest<ResultOf<'refs.list'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.currentBranchName = computed(() => {
      const head = this.head.value;
      return head?.kind === 'branch' ? head.name : undefined;
    });
    this.badgesBySha = computed(() => {
      const map = new Map<string, RefRow[]>();
      const add = (row: RefRow, sha: string) => {
        const existing = map.get(sha);
        if (existing) existing.push(row);
        else map.set(sha, [row]);
      };
      for (const row of this.branches.value) add(row, row.objectId);
      for (const row of this.remoteBranches.value) add(row, row.objectId);
      for (const row of this.tags.value) add(row, row.peeledObjectId ?? row.objectId);
      return map;
    });
    this.worktreeBranches = computed(
      () =>
        new Set(
          this.branches.value
            .filter((row) => row.checkedOutIn !== undefined)
            .map((row) => row.shortName),
        ),
    );
    this.#repo = new RepoScopedReload(bridge, 'gitRefs', {
      kind: 'refsChanged',
      onChanged: () => this.#repo.fireAndForget(() => this.reload()),
    });
  }

  /** Loads refs at once; a freshly opened repo emits no change. */
  setRepoId(repoId: string | undefined): void {
    this.#repo.setRepoId(repoId);
    if (repoId === undefined) {
      this.#clear();
      return;
    }
    this.#repo.fireAndForget(() => this.reload());
  }

  async reload(): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    // A stale reply must not overwrite newer state.
    const outcome = await this.#reloadRequest.run(
      (signal) => this.#bridge.request('refs.list', { repoId }, signal),
      () => this.#repo.isCurrent(repoId),
    );
    if (outcome.status === 'error') throw new Error(outcome.message);
    if (outcome.status !== 'ok') return;
    const result = outcome.value;
    this.branches.value = result.branches;
    this.remoteBranches.value = result.remoteBranches;
    this.tags.value = result.tags;
    this.head.value = result.head;
  }

  /** Applies `OpResult.head` now so the toolbar does not lag the watcher debounce. */
  applyHead(head: HeadState): void {
    this.head.value = head;
  }

  #clear(): void {
    this.branches.value = [];
    this.remoteBranches.value = [];
    this.tags.value = [];
    this.head.value = undefined;
  }

  dispose(): void {
    this.#repo.dispose();
    this.#reloadRequest.abort();
  }
}
