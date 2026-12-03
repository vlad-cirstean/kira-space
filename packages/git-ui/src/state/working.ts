import type { ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';

export type FileChange = ResultOf<'working.detail'>['files'][number];

/** The uncommitted-changes strip's click-through selection: independent of `SelectionState` (no row, no sha: the working tree is not a graph row), as `StashState` is. `App.vue` clears this when a real commit/stash is selected, and clears the other two when this one is, mirroring its `selection.sha` watch between `DetailState`/`StashState`. */
export class WorkingDetailState {
  readonly selected: ShallowRef<boolean> = shallowRef(false);
  readonly files: ShallowRef<readonly FileChange[]> = shallowRef([]);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  readonly #fileList = new FileListCursor();
  /** An index into `files.value`, or `-1` when no file is selected — mirrors `DetailState.
   *  selectedFile` exactly. */
  readonly selectedFile = this.#fileList.selectedFile;
  readonly listMode = this.#fileList.listMode;
  readonly filter = this.#fileList.filter;

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  readonly #detailRequest = createLatestRequest<ResultOf<'working.detail'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
  }

  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
  }

  /** `selected(true)` requests `working.detail` at once; `selected(false)` (a commit/stash selected instead, or the pane closing) aborts any in-flight request and clears the file list, so re-selecting the strip always re-fetches. */
  select(selected: boolean): void {
    this.#detailRequest.abort();
    this.selected.value = selected;
    this.files.value = [];
    this.error.value = undefined;
    this.#fileList.reset();
    if (selected) void this.#requestDetail();
  }

  selectFile(index: number): void {
    this.#fileList.selectFile(index);
  }

  setListMode(mode: FileListMode): void {
    this.#fileList.setListMode(mode);
  }

  setFilter(text: string): void {
    this.#fileList.setFilter(text);
  }

  /** Re-fetches without changing `selected`: the strip's count updates live off `OpsState.statusSummary`, and this lets `App.vue` refresh the open pane's file list on the same signal so it never goes stale across an external edit or a stage/unstage elsewhere. */
  refresh(): void {
    if (this.selected.value) void this.#requestDetail();
  }

  async #requestDetail(): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId) return;
    const outcome = await this.#detailRequest.run(
      (signal) => this.#bridge.request('working.detail', { repoId }, signal),
      () => this.selected.value && this.#repoId === repoId,
    );
    if (outcome.status === 'ok') this.files.value = outcome.value.files;
    else if (outcome.status === 'error') this.error.value = outcome.message;
  }

  dispose(): void {
    this.#detailRequest.abort();
  }
}
