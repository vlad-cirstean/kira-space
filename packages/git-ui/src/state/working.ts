import type { ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';

export type FileChange = ResultOf<'working.detail'>['files'][number];

/** Click-through selection of the uncommitted-changes strip, independent of `SelectionState` (no
 * row, no sha). `App.vue` clears the three selections in turn. */
export class WorkingDetailState {
  readonly selected: ShallowRef<boolean> = shallowRef(false);
  readonly files: ShallowRef<readonly FileChange[]> = shallowRef([]);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  readonly #fileList = new FileListCursor();
  /** Index into `files.value`, or `-1` for none; mirrors `DetailState.selectedFile`. */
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

  /** `selected(true)` requests `working.detail` at once; `selected(false)` aborts any in-flight
   * request and clears the file list, so re-selecting always re-fetches. */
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

  /** Re-fetches without changing `selected`, so `App.vue` can refresh the open file list on
   * `OpsState.statusSummary` changes and never go stale. */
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
