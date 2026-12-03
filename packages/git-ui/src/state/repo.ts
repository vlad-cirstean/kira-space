import type {
  EventPayload,
  GitStatus,
  RepoCandidate,
  RepoOpenResult,
  RepoSummary,
} from '@kira/git-ipc';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';

/** `open()`'s outcome union plus a `'superseded'` case no wire response carries; callers' existing `kind !== 'ok'`
 *  guard already handles it. */
export type RepoOpenOutcome = RepoOpenResult | { readonly kind: 'superseded' };

/** `GitStatus`, the candidate list and the active repo's summary for the live-data strip and repo/branch pickers.
 *  `open()` never decides which repo to open; the UI does. Candidates come only from the workspace's folders, with no
 *  folder-picking request. */
export class RepoState {
  readonly git: ShallowRef<GitStatus>;
  readonly candidates: ShallowRef<readonly RepoCandidate[]> = shallowRef([]);
  readonly activeRepo: ShallowRef<RepoSummary | undefined> = shallowRef(undefined);
  readonly lastChange: ShallowRef<
    { readonly kind: EventPayload<'repo.changed'>['kind']; readonly count: number } | undefined
  > = shallowRef(undefined);
  /** True while any `open()` is in flight; `NoRepositoryPanel.vue` disables its candidate buttons on it so a second
   *  pick cannot race the first. */
  readonly opening: ShallowRef<boolean> = shallowRef(false);

  readonly #bridge: BridgeClient;
  #changeCount = 0;
  /** Each `open()` takes the next token; only the holder of the latest may touch `activeRepo`/`git`. An earlier call
   *  resolving late returns 'superseded'. Mirrors `GraphViewState`'s `#loadGeneration`. */
  #openSequence = 0;
  readonly #unsubscribe: () => void;

  constructor(bridge: BridgeClient, initialGit: GitStatus) {
    this.#bridge = bridge;
    this.git = shallowRef(initialGit);
    this.#unsubscribe = bridge.on('repo.changed', (event) => {
      if (this.activeRepo.value?.repoId !== event.repoId) return;
      this.#changeCount++;
      this.lastChange.value = { kind: event.kind, count: this.#changeCount };
    });
  }

  async refreshList(): Promise<void> {
    const result = await this.#bridge.request('repo.list', {});
    this.candidates.value = result.candidates;
  }

  async open(path: string): Promise<RepoOpenOutcome> {
    const token = ++this.#openSequence;
    this.opening.value = true;
    try {
      const result = await this.#bridge.request('repo.open', { path });
      if (token !== this.#openSequence) return { kind: 'superseded' };
      if (result.kind === 'ok') this.activeRepo.value = result.repo;
      if (result.kind === 'gitUnavailable') this.git.value = result.git;
      return result;
    } finally {
      // A newer call already bumped the sequence past this one — that call owns `opening` now;
      // clearing it here would flip it false out from under the newer call still in flight.
      if (token === this.#openSequence) this.opening.value = false;
    }
  }

  async close(): Promise<void> {
    const repo = this.activeRepo.value;
    if (!repo) return;
    await this.#bridge.request('repo.close', { repoId: repo.repoId });
    this.activeRepo.value = undefined;
    this.lastChange.value = undefined;
  }

  dispose(): void {
    this.#unsubscribe();
  }
}
