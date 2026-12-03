import type { ResultOf, ReviewComment } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { createLatestRequest, runLatest } from '@workbench/behaviour/latest';
import { errorText } from '@workbench/bridge/codedError';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { copyToClipboard } from './clipboardActions.ts';
import { isCancelledTransport } from './isCancelled.ts';

/** No `base`: a comment is a fact about a branch's own review, not a comparison. */
export interface ReviewCommentsTarget {
  readonly repoId: string;
  readonly branch: string;
}

/** Supersede-and-verify as `DetailState`: each request checks its target is still current
 * before committing. */
export class ReviewCommentsState {
  readonly comments: ShallowRef<readonly ReviewComment[]> = shallowRef([]);
  readonly loading: ShallowRef<boolean> = shallowRef(false);
  readonly loadError: ShallowRef<string | undefined> = shallowRef(undefined);
  /** The delete and clear-all buttons disable while true, so a double click cannot race two
   * writes. */
  readonly pending: ShallowRef<boolean> = shallowRef(false);
  /** Inline two-step clear-all confirmation (as `RefsPopover.vue`'s `confirmForceDelete`):
   * never a modal, never one unconfirmed destructive click. */
  readonly confirmingClear: ShallowRef<boolean> = shallowRef(false);
  readonly announcement: ShallowRef<string> = shallowRef('');

  readonly #bridge: BridgeClient;
  readonly #unsubscribeChanged: () => void;
  #target: ReviewCommentsTarget | undefined;
  readonly #loadRequest =
    createLatestRequest<ResultOf<'review.comment.list'>>(isCancelledTransport);

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    // Refresh on `repo.changed`: a landed commit can move every anchor.
    this.#unsubscribeChanged = bridge.on('repo.changed', (event) => {
      if (event.kind !== 'refsChanged') return;
      if (!this.#target || this.#target.repoId !== event.repoId) return;
      void this.#load();
    });
  }

  setTarget(target: ReviewCommentsTarget | undefined): void {
    this.#loadRequest.abort();
    this.#target = target;
    this.comments.value = [];
    this.loadError.value = undefined;
    this.confirmingClear.value = false;
    this.pending.value = false;
    if (target) void this.#load();
  }

  /** A plain re-fetch against the current target, on becoming the active pane and after
   * every editor-side mutation. */
  async reload(): Promise<void> {
    await this.#load();
  }

  async #load(): Promise<void> {
    const target = this.#target;
    if (!target) return;
    await runLatest(this.#loadRequest, {
      request: (signal) =>
        this.#bridge.request(
          'review.comment.list',
          { repoId: target.repoId, branch: target.branch },
          signal,
        ),
      stillCurrent: () => this.#target === target,
      onResult: (result) => {
        this.comments.value = result.comments;
      },
      onError: (message) => {
        this.loadError.value = message;
      },
      setLoading: (loading) => {
        this.loading.value = loading;
      },
    });
  }

  /** Applies the server's scoped, idempotent delete and drops it locally, with no second
   * `review.comment.list` round trip. */
  async remove(id: string): Promise<void> {
    const target = this.#target;
    if (!target || this.pending.value) return;
    this.pending.value = true;
    try {
      await this.#bridge.request('review.comment.remove', {
        repoId: target.repoId,
        branch: target.branch,
        id,
      });
      if (this.#target !== target) return;
      this.comments.value = this.comments.value.filter((c) => c.id !== id);
    } catch (error) {
      if (this.#target === target) {
        this.announcement.value = errorText(error);
      }
    } finally {
      if (this.#target === target) this.pending.value = false;
    }
  }

  confirmClear(): void {
    this.confirmingClear.value = true;
  }

  cancelClear(): void {
    this.confirmingClear.value = false;
  }

  /** Scoped to this session's comments: never `review_file`/`review_range`, never the
   * session row. */
  async clear(): Promise<void> {
    const target = this.#target;
    if (!target || this.pending.value) return;
    this.pending.value = true;
    try {
      const result = await this.#bridge.request('review.comment.clear', {
        repoId: target.repoId,
        branch: target.branch,
      });
      if (this.#target !== target) return;
      this.comments.value = [];
      this.announcement.value = t('git.review.comments.cleared.announce', {
        count: result.removed,
      });
    } catch (error) {
      if (this.#target === target) {
        this.announcement.value = errorText(error);
      }
    } finally {
      this.confirmingClear.value = false;
      if (this.#target === target) this.pending.value = false;
    }
  }

  /** The prompt text is produced server-side, never a client-side render. */
  async exportText(): Promise<string> {
    const target = this.#target;
    if (!target) return '';
    const result = await this.#bridge.request('review.comment.export', {
      repoId: target.repoId,
      branch: target.branch,
    });
    return result.text;
  }

  async copyForAi(): Promise<void> {
    if (!this.#target) return;
    try {
      const outcome = await copyToClipboard(
        this.#bridge,
        await this.exportText(),
        t('git.copy.reviewComments.announce'),
      );
      this.announcement.value = outcome.message;
    } catch (error) {
      this.announcement.value = errorText(error);
    }
  }

  dispose(): void {
    this.#loadRequest.abort();
    this.#unsubscribeChanged();
  }
}
