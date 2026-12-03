import type { ResultOf } from '@kira/git-ipc';
import { createLatestRequest } from '@workbench/behaviour/latest';
import { type Ref, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { FileListCursor, type FileListMode } from './fileListCursor.ts';
import { isCancelledTransport } from './isCancelled.ts';
import { createAnnouncementRef } from './liveAnnouncements.ts';

export type CommitDetail = ResultOf<'commit.detail'>;

export type { FileListMode } from './fileListCursor.ts';

/**
 * The detail pane's state machine, outside any SFC so transitions are testable and the components
 * can mount in a sidebar. Every field is `shallowRef`: `detail` payloads are plain data.
 *
 * The graph tree opens the host's diff editor (`DetailPane.vue` wires `actions.openInEditor`), so
 * this class owns no embedded diff. `selectedFile` drives the tree's selected-row highlight and
 * file cursor.
 *
 * **Sequencing.** Selecting a new commit aborts any in-flight `commit.detail` (one request per
 * kind, as `GraphViewState`). An abort racing a resolution can still resolve, so every response
 * also checks, before committing to a ref, that its sha/parentIndex is still selected; otherwise it
 * is dropped silently.
 */
export class DetailState {
  readonly sha: ShallowRef<string | null> = shallowRef(null);
  readonly parentIndex: ShallowRef<number> = shallowRef(0);
  readonly detail: ShallowRef<CommitDetail | undefined> = shallowRef(undefined);
  readonly error: ShallowRef<string | undefined> = shallowRef(undefined);

  readonly #fileList = new FileListCursor();
  /** An index into `detail.value.files`, or `-1` when no file is selected. */
  readonly selectedFile = this.#fileList.selectedFile;
  readonly listMode = this.#fileList.listMode;
  readonly filter = this.#fileList.filter;

  /** The copy/"Go to file" outcome text for `App.vue`'s shared live region. A plain string, not a
   *  queue: a second announcement replaces the first. */
  readonly announcement: Ref<string> = createAnnouncementRef();

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  readonly #detailRequest = createLatestRequest<CommitDetail>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
  }

  /** Called whenever the active repo changes — `commit.detail` needs a `repoId`, and this class
   *  does not otherwise track which repo it belongs to. */
  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
  }

  /**
   * Selects a different commit: resets `parentIndex` to 0 and clears `selectedFile` (it may not
   * exist in the other commit's tree). Selecting the same sha again is the toggle and never
   * reaches this method.
   */
  select(sha: string | null): void {
    this.#detailRequest.abort();
    this.sha.value = sha;
    this.parentIndex.value = 0;
    this.detail.value = undefined;
    this.error.value = undefined;
    this.#fileList.reset();
    if (sha !== null) void this.#requestDetail();
  }

  /** Re-requests the detail for the same commit against a different parent (merges only). The file
   *  list is per-parent, so `selectedFile` resets as on a commit change; `sha` is untouched. */
  setParentIndex(index: number): void {
    if (this.parentIndex.value === index) return;
    this.parentIndex.value = index;
    this.#fileList.reset();
    void this.#requestDetail();
  }

  /** Moves the file cursor (click, `Enter`, arrow-nav in `FileTree.vue`); the tree's selected-row
   *  highlight follows, independent of whether the click also opened a diff (`openFile` emit). */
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
