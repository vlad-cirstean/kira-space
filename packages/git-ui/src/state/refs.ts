import type { HeadState, RefRow, ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type ComputedRef, computed, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { RepoScopedReload } from './repoScopedReload.ts';

/** The ref list as reactive state: loads when a repo opens, reloads on `repo.changed` with `kind === "refsChanged"`
 *  (`packages/git/src/watcher.ts`), and derives `currentBranchName`, `badgesBySha` and `worktreeBranches` once for
 *  `RefsPopover.vue`, `TagList.vue` and `refBadges.ts`. */
export class RefsState {
  readonly branches: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly remoteBranches: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly tags: ShallowRef<readonly RefRow[]> = shallowRef([]);
  readonly head: ShallowRef<HeadState | undefined> = shallowRef(undefined);

  /** The toolbar's `[branch ▾]` label — `undefined` on a detached/unborn HEAD, where there is no
   *  branch name to show (the toolbar falls back to the short sha or "unborn" itself). */
  readonly currentBranchName: ComputedRef<string | undefined>;
  /** Refs whose `objectId` (or annotated tag `peeledObjectId`) is a commit; computed once per reload, not per
   *  rendered row. */
  readonly badgesBySha: ComputedRef<ReadonlyMap<string, readonly RefRow[]>>;
  /** Branch short names checked out in another worktree (`RepoService.refs` scopes `checkedOutIn` to
   *  not-this-session): why a branch cannot be checked out. */
  readonly worktreeBranches: ComputedRef<ReadonlySet<string>>;

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  /** F5: a `refsChanged` event fired twice in quick succession can reply out of order — only the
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

  /** Called per repo open/close (`App.vue`'s `handleRepoOpened`): loads refs immediately, since a freshly opened
   *  repo's refs are not "changed", just not loaded. */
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
    // A repo switch or close during the request, or two quick `refsChanged` events, must not let a stale reply
    // overwrite newer state.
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

  /** `ops.ts` step 4: applies an `OpResult.head` synchronously so the toolbar branch name does not lag the watcher
   *  debounce. Leaves `branches`/`tags`/`remoteBranches` to the next `reload()`. */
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
