import type { FileChange, ResultOf, StashEntry } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { errorText } from '@workbench/bridge/codedError';
import { type ComputedRef, computed, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { RepoScopedReload } from './repoScopedReload.ts';

/**
 * The stash stack as reactive state, shaped like `RefsState` so `StashList.vue` consumes it
 * directly: a stash is as ref-shaped as branches/tags, addressed by `stash@{index}`/sha.
 *
 * **Refresh.** Reloaded on the `repo.changed` signal `RefsState` listens to (`kind ===
 * "refsChanged"`): every stash mutation (push/apply/pop/drop/branch) writes `refs/stash` like any
 * ref write, so `watcher.ts`'s refs-dir coverage fires it and `ops.ts`'s stash methods do not call
 * `reload()` themselves.
 *
 * **Selection.** A stash is selectable like a commit, so this class holds the same "selected sha +
 * its loaded file list" shape as `DetailState`; the two selections are independent (`App.vue`
 * decides which pane wins when both exist).
 */
export class StashState {
  readonly entries: ShallowRef<readonly StashEntry[]> = shallowRef([]);
  /** `null` selects nothing. Otherwise the sha of the entry whose file list `changes` holds —
   *  kept as a sha, not the `StashEntry` itself, so a stack reshuffle (another pop/drop) that
   *  drops this entry out of `entries` is detectable (`selected` below reads back `undefined`)
   *  rather than silently pinning a stale snapshot. */
  readonly selectedSha: ShallowRef<string | null> = shallowRef(null);
  readonly changes: ShallowRef<readonly FileChange[] | undefined> = shallowRef(undefined);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  /** The selected entry itself, or `undefined` once it is no longer in `entries` —
   *  `StashList.vue`/`StashDetailPane.vue` read this, never re-derive it by scanning `entries`
   *  on their own. */
  readonly selected: ComputedRef<StashEntry | undefined>;

  // -------------------------------------------------------------------------------------
  // The detail pane. `StashDetailPane.vue`'s tree opens the host's native diff editor
  // (`actions.openInEditor`, with `fallbackSha: entry.untrackedSha` for the untracked-file retry),
  // as `DetailState`. `selectedFile` drives the tree's selected-row highlight and file cursor.
  // -------------------------------------------------------------------------------------
  readonly #fileList = new FileListCursor();
  readonly selectedFile = this.#fileList.selectedFile;
  readonly listMode = this.#fileList.listMode;
  readonly filter = this.#fileList.filter;

  readonly #bridge: BridgeClient;
  readonly #repo: RepoScopedReload;
  #showController: AbortController | undefined;
  /** F5: a `refsChanged` event fired twice in quick succession can reply out of order. */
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

  /** Called once per repo open/close, exactly like `RefsState.setRepoId`/`DetailState.setRepoId`
   *  — loads the new repo's stash stack immediately rather than waiting on a `repo.changed` event
   *  that a freshly opened repo has no reason to ever emit. */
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
    // A repo switch (or close) that lands while this request was in flight must not let a stale
    // reply overwrite the newer repo's own state — the same guard `RefsState.reload` makes — and
    // F5: two `refsChanged` events in quick succession must not let the older one land last.
    const outcome = await this.#reloadRequest.run(
      (signal) => this.#bridge.request('stash.list', { repoId }, signal),
      () => this.#repo.isCurrent(repoId),
    );
    if (outcome.status === 'error') throw new Error(outcome.message);
    if (outcome.status !== 'ok') return;
    this.entries.value = outcome.value.entries;
  }

  /** `StashList.vue`'s row click/Enter, and the graph's own stash-node
   *  selection — `null` clears the selection without a round trip. Re-selecting the
   *  already-selected sha is a no-op, matching `DetailState.select`'s sibling convention for a
   *  commit row. */
  select(sha: string | null): void {
    if (sha === this.selectedSha.value) return;
    this.#showController?.abort();
    this.selectedSha.value = sha;
    this.changes.value = undefined;
    this.error.value = undefined;
    this.#fileList.reset();
    if (sha !== null) void this.#requestShow(sha);
  }

  /** `StashDetailPane.vue`'s tree click/arrow-nav — mirrors `DetailState.selectFile` exactly (P5
   * W8's own convention): purely the cursor/selection now, no diff to open from here —
   * the tree's own `openFile` emit opens directly through `actions.openInEditor`. */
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
