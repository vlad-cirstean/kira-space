import type { ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type Ref, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { createAnnouncementRef } from './liveAnnouncements.ts';

export type CommitDetail = ResultOf<'commit.detail'>;

export type { FileListMode } from './fileListCursor.ts';

/** Outside any SFC for testability. An abort can still resolve, so every response checks its
 * sha/parentIndex is still selected. */
export class DetailState {
  readonly sha: ShallowRef<string | null> = shallowRef(null);
  readonly parentIndex: ShallowRef<number> = shallowRef(0);
  readonly detail: ShallowRef<CommitDetail | undefined> = shallowRef(undefined);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  readonly #fileList = new FileListCursor();
  readonly selectedFile = this.#fileList.selectedFile;
  readonly listMode = this.#fileList.listMode;
  readonly filter = this.#fileList.filter;

  /** A plain string, not a queue: a second announcement replaces the first. */
  readonly announcement: Ref<string> = createAnnouncementRef();

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  readonly #detailRequest = createLatestRequest<CommitDetail>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
  }

  /** `commit.detail` needs a `repoId`; this class does not otherwise track its repo. */
  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
  }

  /** Resets `parentIndex` to 0 and clears `selectedFile` (it may not exist in the other
   * tree). */
  select(sha: string | null): void {
    this.#detailRequest.abort();
    this.sha.value = sha;
    this.parentIndex.value = 0;
    this.detail.value = undefined;
    this.error.value = undefined;
    this.#fileList.reset();
    if (sha !== null) void this.#requestDetail();
  }

  /** The file list is per-parent, so `selectedFile` resets as on a commit change. */
  setParentIndex(index: number): void {
    if (this.parentIndex.value === index) return;
    this.parentIndex.value = index;
    this.#fileList.reset();
    void this.#requestDetail();
  }

  /** The tree's selected-row highlight follows, whether or not the click also opened a diff. */
  selectFile(index: number): void {
    this.#fileList.selectFile(index);
  }

  setListMode(mode: FileListMode): void {
    this.#fileList.setListMode(mode);
  }

  setFilter(text: string): void {
    this.#fileList.setFilter(text);
  }

  announce(text: string): void {
    this.announcement.value = text;
  }

  async #requestDetail(): Promise<void> {
    const repoId = this.#repoId;
    const sha = this.sha.value;
    if (!repoId || !sha) return;
    const parentIndex = this.parentIndex.value;
    const outcome = await this.#detailRequest.run(
      (signal) => this.#bridge.request('commit.detail', { repoId, sha, parentIndex }, signal),
      () => this.sha.value === sha && this.parentIndex.value === parentIndex,
    );
    if (outcome.status === 'ok') this.detail.value = outcome.value;
    else if (outcome.status === 'error') this.error.value = outcome.message;
  }

  dispose(): void {
    this.#detailRequest.abort();
  }
}
