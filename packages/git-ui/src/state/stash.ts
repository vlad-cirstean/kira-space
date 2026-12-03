import type { FileChange, ResultOf, StashEntry } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { errorText } from '@workbench/bridge/codedError';
import { type ComputedRef, computed, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { RepoScopedReload } from './repoScopedReload.ts';

/** Stash stack shaped like `RefsState`. Reloaded on `refsChanged`: every stash mutation writes
 * `refs/stash`, so `ops.ts`'s stash methods never call `reload()`. */
export class StashState {
  readonly entries: ShallowRef<readonly StashEntry[]> = shallowRef([]);
  /** `null` selects nothing. A sha, not the `StashEntry`, so a reshuffle that drops the entry
   * reads back `undefined` instead of pinning a stale snapshot. */
  readonly selectedSha: ShallowRef<string | null> = shallowRef(null);
  readonly changes: ShallowRef<readonly FileChange[] | undefined> = shallowRef(undefined);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  /** `undefined` once it is no longer in `entries`; read this, never re-derive it. */
  readonly selected: ComputedRef<StashEntry | undefined>;

  // `selectedFile` drives the tree's highlight and file cursor; opening uses `actions.openInEditor`
  // with `fallbackSha: entry.untrackedSha` for the untracked retry.
  readonly #fileList = new FileListCursor();
  readonly selectedFile = this.#fileList.selectedFile;
  readonly listMode = this.#fileList.listMode;
  readonly filter = this.#fileList.filter;

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  #showController: AbortController | undefined;
  readonly #reloadRequest = createLatestRequest<ResultOf<'stash.list'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.selected = computed(() => {
      const sha = this.selectedSha.value;
      if (sha === null) return undefined;
      return this.entries.value.find((entry) => entry.sha === sha);
    });
    this.#repo = new RepoScopedReload(bridge, 'gitStash', {
      kind: 'refsChanged',
      onChanged: () => this.#repo.fireAndForget(() => this.reload()),
    });
  }

  /** Called once per repo open/close; loads at once, since a freshly opened repo emits no
   * `repo.changed`. */
  setRepoId(repoId: string | undefined): void {
    this.#repo.setRepoId(repoId);
    if (repoId === undefined) {
      this.#clear();
      return;
    }
    this.selectedSha.value = null;
    this.changes.value = undefined;
    this.error.value = undefined;
    this.#repo.fireAndForget(() => this.reload());
  }

  async reload(): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    // A repo switch or close mid-request must not let a stale reply overwrite the newer repo's
    // state, as `RefsState.reload` guards.
    const outcome = await this.#reloadRequest.run(
      (signal) => this.#bridge.request('stash.list', { repoId }, signal),
      () => this.#repo.isCurrent(repoId),
    );
    if (outcome.status === 'error') throw new Error(outcome.message);
    if (outcome.status !== 'ok') return;
    this.entries.value = outcome.value.entries;
  }

  /** Re-selecting the selected sha is a no-op; `null` clears without a round trip. */
  select(sha: string | null): void {
    if (sha === this.selectedSha.value) return;
    this.#showController?.abort();
    this.selectedSha.value = sha;
    this.changes.value = undefined;
    this.error.value = undefined;
    this.#fileList.reset();
    if (sha !== null) void this.#requestShow(sha);
  }

  /** Mirrors `DetailState.selectFile`: cursor/selection only; the tree's `openFile` emit opens
   * directly through `actions.openInEditor`. */
  selectFile(index: number): void {
    this.#fileList.selectFile(index);
  }

  setListMode(mode: FileListMode): void {
    this.#fileList.setListMode(mode);
  }

  setFilter(text: string): void {
    this.#fileList.setFilter(text);
  }

  async #requestShow(sha: string): Promise<void> {
    const repoId = this.#repo.repoId;
    if (repoId === undefined) return;
    const controller = new AbortController();
    this.#showController = controller;
    try {
      const result = await this.#bridge.request('stash.show', { repoId, sha }, controller.signal);
      if (this.selectedSha.value !== sha) return;
      this.changes.value = result.changes;
    } catch (error) {
      if (error instanceof TransportError && error.code === 'cancelled') return;
      if (this.selectedSha.value !== sha) return;
      this.error.value = errorText(error);
    } finally {
      if (this.#showController === controller) this.#showController = undefined;
    }
  }

  #clear(): void {
    this.#showController?.abort();
    this.entries.value = [];
    this.selectedSha.value = null;
    this.changes.value = undefined;
    this.error.value = undefined;
    this.#fileList.reset();
  }

  dispose(): void {
    this.#repo.dispose();
    this.#showController?.abort();
    this.#reloadRequest.abort();
  }
}
