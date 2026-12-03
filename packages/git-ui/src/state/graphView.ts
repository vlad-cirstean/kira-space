import type { CommitStore, LayoutChunk, RowPlan } from '@kira/git-core';
import { identityRowPlan, projectLayoutInput } from '@kira/git-core';
import type { StreamChunkOf } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { logError } from '@workbench/bridge/log';
import { markRaw, type Ref, type ShallowRef, shallowRef, watch } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import {
  createLayoutClient,
  type LayoutClient,
  LayoutClientStaleError,
} from '../graph/layoutClient.ts';
import { LayoutStore } from '../graph/layoutStore.ts';
import { createCancellableTimer } from './cancellableTimer.ts';
import { composeGraphFailureNotice, type FailureNotice } from './failureNotice.ts';
import type { GraphOrderState } from './graphOrder.ts';
import { composeRevealSearchHitAnnouncement, createAnnouncementRef } from './liveAnnouncements.ts';
import { type ChunkSource, PackedStreamState } from './packedStream.ts';
import { AUTO_REFRESH_COALESCE_MS, AUTO_REFRESH_MIN_GAP_MS } from './refreshTiming.ts';

export type { ChunkSource };
export type LoadingState = 'idle' | 'streaming' | 'loadingMore' | 'refreshing';

/** UI half of cache/rehydration; `generation` makes a reset visible (the same `loadedRows` would
 * keep SlickGrid's stale cache). */
export class GraphViewState {
  readonly store: CommitStore;
  readonly layout: LayoutStore;
  /** The plan `layout` was built for; a mismatch means every lane read from `layout` belongs to
   * a different commit. */
  #layoutPlan: RowPlan;
  readonly loadedRows: ShallowRef<number>;
  readonly remaining: ShallowRef<number>;
  readonly exhausted: ShallowRef<boolean>;
  readonly lastChunkSource: ShallowRef<ChunkSource | undefined>;
  readonly laneCount: ShallowRef<number> = shallowRef(0);
  /** Current `RowPlan` (branch-grouped, or `identityRowPlan` with no `#order`), translating
   * display rows to store rows; new object per publish. */
  readonly plan: ShallowRef<RowPlan> = shallowRef(identityRowPlan(0));
  readonly loading: ShallowRef<LoadingState> = shallowRef('idle');
  readonly generation: ShallowRef<number>;
  /** `revealSha` live-region text; `App.vue` forwards it. */
  readonly announcement: Ref<string> = createAnnouncementRef();
  /** Latest stream failure for the visible banner; cleared by the next good chunk and on
   * `reset()`. */
  readonly streamFailure: ShallowRef<FailureNotice | undefined> = shallowRef(undefined);
  /** True during an auto-triggered `refresh()`: `App.vue` then neither moves scroll nor
   * announces. */
  readonly autoRefreshing: ShallowRef<boolean> = shallowRef(false);

  readonly #packed: PackedStreamState;
  readonly #bridge: BridgeClient;
  readonly #layoutClient: LayoutClient;
  readonly #order: GraphOrderState | undefined;
  readonly #planListeners = new Set<(plan: RowPlan) => void>();
  #abortController: AbortController | undefined;
  #loadController: AbortController | undefined;
  #repoId: string | undefined;
  #layoutSubmitMarked = false;
  /** Bumped by `reset()`: a stale `#runLoad` skips the post-request resync instead of reopening
   * the old stream. */
  #loadGeneration = 0;
  #layoutPending = false;
  #layoutDraining = false;
  #layoutDrain: Promise<void> | undefined;

  readonly #unsubscribeChanged: () => void;
  readonly #unsubscribeLoading: () => void;
  readonly #autoRefreshTimer = createCancellableTimer(() => {
    void this.#runAutoRefresh();
  }, AUTO_REFRESH_COALESCE_MS);
  #autoRefreshPending = false;
  #suspended = false;
  #lastAutoRefreshAt = 0;

  /** Optional `order`: omitted gets the identity plan; given, `#rebuildLayout` rebuilds its plan
   * on every call (see `rebuildOrder()`). */
  constructor(
    bridge: BridgeClient,
    layoutClient: LayoutClient = createLayoutClient(),
    order?: GraphOrderState,
  ) {
    this.#bridge = bridge;
    this.#layoutClient = layoutClient;
    this.#order = order;
    this.#layoutPlan = this.plan.value;
    this.#packed = new PackedStreamState({ stageRestarts: true });
    this.store = this.#packed.store;
    this.loadedRows = this.#packed.loadedRows;
    this.remaining = this.#packed.remaining;
    this.exhausted = this.#packed.exhausted;
    this.lastChunkSource = this.#packed.lastChunkSource;
    this.generation = this.#packed.generation;
    this.layout = markRaw(new LayoutStore());

    this.#unsubscribeChanged = bridge.on('repo.changed', (event) => {
      if (event.kind !== 'refsChanged') return;
      if (event.repoId !== this.#repoId) return;
      this.#scheduleAutoRefresh();
    });
    // A signal arriving during a load or manual refresh is deferred, not dropped: auto-refresh runs
    // once `loading` is idle.
    this.#unsubscribeLoading = watch(this.loading, (state) => {
      if (state !== 'idle' || !this.#autoRefreshPending) return;
      this.#autoRefreshPending = false;
      this.#scheduleAutoRefresh();
    });
  }

  /** Opens `graph.stream`, superseding any open one; a restart at row 0 streams into a staging
   * store swapped in later. */
  async openStream(
    repoId: string,
    resumeThroughRow: number = this.loadedRows.value,
  ): Promise<void> {
    this.#repoId = repoId;
    this.#abortController?.abort();
    const controller = new AbortController();
    this.#abortController = controller;
    if (this.loading.value === 'idle') this.loading.value = 'streaming';
    let ended = false;
    try {
      await this.#bridge.stream(
        'graph.stream',
        { repoId, resumeThroughRow },
        (chunk) => this.#applyChunk(chunk),
        controller.signal,
      );
      ended = !controller.signal.aborted;
    } finally {
      if (this.#abortController === controller) {
        if (ended) {
          if (this.#packed.finishStaging()) this.#queueLayoutRebuild();
        } else {
          this.#packed.discardStaging();
        }
      }
      // The plan lags the store by the in-flight relayout; going idle first would run `App.vue`'s
      // viewport restore against a too-short plan.
      await this.#layoutDrain;
      if (this.#abortController === controller) {
        this.#abortController = undefined;
        if (this.loading.value === 'streaming') this.loading.value = 'idle';
      }
    }
  }

  /** Loads `pages` more via `graph.loadMore`, then re-opens `graph.stream` from `loadedRows` (a
   * kept-open stream would span a webview disposal the host cannot see). */
  async loadMore(pages = 1): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId || this.loading.value !== 'idle') return;
    const controller = new AbortController();
    this.#loadController = controller;
    try {
      await this.#runLoad('loadingMore', () =>
        this.#bridge.request('graph.loadMore', { repoId, pages }, controller.signal),
      );
    } finally {
      if (this.#loadController === controller) this.#loadController = undefined;
    }
  }

  /** Loops `loadMore` until exhaustion (Alt-click); `cancelLoad()` stops between pages, keeping
   * the in-flight one. */
  async loadAll(): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId || this.loading.value !== 'idle') return;
    const controller = new AbortController();
    this.#loadController = controller;
    try {
      while (!this.exhausted.value && !controller.signal.aborted) {
        const before = this.loadedRows.value;
        await this.#runLoad('loadingMore', () =>
          this.#bridge.request('graph.loadMore', { repoId, pages: 1 }, controller.signal),
        );
        // Stop on a page that appended no rows, whatever `exhausted` says: a re-stream that never
        // reports it would spin forever repacking history.
        if (this.loadedRows.value === before) break;
      }
    } finally {
      if (this.#loadController === controller) this.#loadController = undefined;
    }
  }

  /** Resolves a tail search hit (`row` `-1`) via `loadAll()`'s loop; returns `"cancelled"`, not
   * `"notFound"`, when aborted or superseded. */
  async revealSha(sha: string, signal: AbortSignal): Promise<'found' | 'notFound' | 'cancelled'> {
    if (this.store.rowOfSha(sha) >= 0) return 'found';
    const repoId = this.#repoId;
    if (!repoId || this.loading.value !== 'idle' || signal.aborted) return 'cancelled';
    const controller = new AbortController();
    this.#loadController = controller;
    const onExternalAbort = (): void => controller.abort();
    signal.addEventListener('abort', onExternalAbort);
    this.announcement.value = composeRevealSearchHitAnnouncement('loading');
    try {
      while (this.store.rowOfSha(sha) < 0 && !this.exhausted.value && !controller.signal.aborted) {
        const before = this.loadedRows.value;
        await this.#runLoad('loadingMore', () =>
          this.#bridge.request('graph.loadMore', { repoId, pages: 1 }, controller.signal),
        );
        // Same no-progress termination guard as `loadAll()`.
        if (this.loadedRows.value === before) break;
      }
    } finally {
      signal.removeEventListener('abort', onExternalAbort);
      if (this.#loadController === controller) this.#loadController = undefined;
    }
    if (controller.signal.aborted) return 'cancelled';
    const found = this.store.rowOfSha(sha) >= 0;
    if (!found) this.announcement.value = composeRevealSearchHitAnnouncement('notFound');
    return found ? 'found' : 'notFound';
  }

  /** Full re-query bypassing caches: marks the host stale, then re-opens `graph.stream` from 0
   * as a staged restart; old history stays until `commitStaged` bumps `generation`. */
  async refresh(): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId || this.loading.value !== 'idle') return;
    await this.#runLoad('refreshing', () => this.#bridge.request('graph.refresh', { repoId }));
  }

  /** One load operation then the cache-only stream re-open under one `loading` state; the resync
   * runs even on cancel, so rows read become visible. */
  async #runLoad(state: LoadingState, request: () => Promise<unknown>): Promise<void> {
    try {
      await this.#runLoadSteps(state, request);
    } catch (error) {
      if (!(error instanceof TransportError && error.code === 'cancelled')) {
        const detail = errorText(error);
        this.streamFailure.value = composeGraphFailureNotice(
          t('git.graph.loadFailed.error'),
          detail,
          false,
        );
      }
      throw error;
    }
  }

  async #runLoadSteps(state: LoadingState, request: () => Promise<unknown>): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId) return;
    const generation = this.#loadGeneration;
    this.loading.value = state;
    try {
      await request();
    } catch (error) {
      if (!(error instanceof TransportError && error.code === 'cancelled')) throw error;
      // Cancelled mid-request: still resync, so rows the host already read land instead of being
      // dropped.
    } finally {
      // A `reset()` landed mid-request: the new repo's `openStream()` drives `loading`, so
      // resyncing here would reopen the old stream over it.
      if (generation === this.#loadGeneration) {
        try {
          await this.openStream(repoId, this.loadedRows.value);
          // A re-stream emitting nothing never calls `#applyChunk`, leaving exhausted/remaining
          // stale; `graph.status` answers. Log, so a failure cannot mask the load or stick
          // `loading`.
          try {
            const status = await this.#bridge.request('graph.status', { repoId });
            this.#packed.applyStatus(status.remaining, status.exhausted);
          } catch (statusError) {
            logError('graphView', 'graph.status failed after load', statusError);
          }
        } finally {
          if (generation === this.#loadGeneration) this.loading.value = 'idle';
        }
      }
    }
  }

  /** Aborts the in-flight load; the `#runLoad` resync in `finally` keeps what was read. */
  cancelLoad(): void {
    this.#loadController?.abort();
  }

  /** Called synchronously inside every publish of `plan`, `layout` and `laneCount`; returns an
   * unsubscribe. */
  onPlanPublished(handler: (plan: RowPlan) => void): () => void {
    this.#planListeners.add(handler);
    return () => this.#planListeners.delete(handler);
  }

  /** Clears every loaded row before streaming a new repo; aborts loads and bumps
   * `#loadGeneration` so a stale `#runLoad` cannot reopen the old stream. */
  reset(): void {
    this.#loadController?.abort();
    this.#loadController = undefined;
    this.#loadGeneration++;
    this.loading.value = 'idle';
    this.streamFailure.value = undefined;
    // `#layoutClient.reset()` makes an in-flight relayout a no-op `LayoutClientStaleError`: a
    // running `#drainLayoutRebuilds` sees nothing pending and exits.
    this.#layoutPending = false;
    this.#resetLayout();
    this.#packed.reset();
    this.#cancelAutoRefresh();
  }

  /** The stream can no longer be trusted: announce, show the banner, ask the host to log it (a
   * failed report never masks the failure). */
  #failCorrupted(): void {
    const title = t('git.graph.corrupted.error');
    const detail = t('git.graph.corruptedDetail.error');
    this.announcement.value = `${title} ${detail}`;
    this.streamFailure.value = composeGraphFailureNotice(title, detail, true);
    const repoId = this.#repoId;
    if (repoId) {
      this.#bridge
        .request('graph.reportFailure', { repoId, reason: 'corrupted' })
        .catch((error: unknown) => {
          logError('graphView', 'reporting a corrupted stream failed', error);
        });
    }
  }

  /** Coalesces arrivals within `AUTO_REFRESH_COALESCE_MS` and keeps `AUTO_REFRESH_MIN_GAP_MS`
   * since the last auto-refresh; one delay covers both. */
  #scheduleAutoRefresh(): void {
    if (this.#suspended) {
      this.#autoRefreshPending = true;
      return;
    }
    if (this.#autoRefreshTimer.pending) return;
    const sinceLastRefresh = Date.now() - this.#lastAutoRefreshAt;
    const delay = Math.max(AUTO_REFRESH_COALESCE_MS, AUTO_REFRESH_MIN_GAP_MS - sinceLastRefresh);
    this.#autoRefreshTimer.start(delay);
  }

  /** A hidden kept-mounted host defers auto-refresh: signals collapse into one run when it shows
   * again. */
  setSuspended(suspended: boolean): void {
    this.#suspended = suspended;
    if (suspended || !this.#autoRefreshPending) return;
    this.#autoRefreshPending = false;
    this.#scheduleAutoRefresh();
  }

  async #runAutoRefresh(): Promise<void> {
    if (this.loading.value !== 'idle') {
      this.#autoRefreshPending = true;
      return;
    }
    this.autoRefreshing.value = true;
    try {
      // Nominally redundant (host already marked the walk stale), but `MarkRefresh` and `MarkStale`
      // differ; one extra ~1 ms request keeps one refresh path.
      await this.refresh();
    } catch (error) {
      // Logged here, not in `refresh()`: no caller to hand a rejection to, and direct callers still
      // see the throw.
      logError('graphView', '#runAutoRefresh failed', error);
    } finally {
      this.autoRefreshing.value = false;
      this.#lastAutoRefreshAt = Date.now();
    }
  }

  #cancelAutoRefresh(): void {
    this.#autoRefreshTimer.stop();
    this.#autoRefreshPending = false;
  }

  /** False in grouped mode when `plan` and `layout` differ (a collapse reset): `graphColumn.ts`
   * then draws no lanes. Identity mode never moves rows. */
  get layoutCurrent(): boolean {
    return this.#order === undefined || this.#layoutPlan === this.plan.value;
  }

  #resetLayout(): void {
    this.#layoutClient.reset();
    this.#publish(identityRowPlan(0), undefined);
  }

  /** The one place `layout`, `#layoutPlan`, `plan` and `laneCount` change; `clear()` and
   * `append()` share a synchronous block so `laneCount` never passes 0. */
  #publish(plan: RowPlan, layoutChunk: LayoutChunk | undefined): void {
    this.layout.clear();
    if (layoutChunk) this.layout.append(layoutChunk);
    this.#layoutPlan = plan;
    this.plan.value = plan;
    this.laneCount.value = this.layout.laneCount;
    for (const listener of this.#planListeners) listener(plan);
  }

  /** Rebuilds `#order`'s plan and lays out the whole list in one worker pass: new rows scatter
   * into existing groups. */
  async #rebuildLayout(): Promise<void> {
    const pending = this.#packed.pendingStore;
    const source = pending ?? this.store;
    const pendingRows = source.rowCount;
    this.#order?.rebuild(source, this.generation.value);
    const plan = this.#order?.plan.value ?? identityRowPlan(source.rowCount);
    const input = projectLayoutInput(plan, source.layoutInput(0, source.rowCount));

    // Worker round trip of the first relayout only, so a first-paint miss is attributable to this
    // hop.
    const markSubmit = !this.#layoutSubmitMarked;
    if (markSubmit) performance.mark('kira:layout-submit-start');
    this.#layoutClient.reset(); // every rebuild starts a fresh pass, never a resumed one
    let layoutChunk: LayoutChunk;
    try {
      layoutChunk = await this.#layoutClient.submit(input);
    } catch (error) {
      // A newer rebuild's `reset()` marked this submit stale; its result should land, not this one.
      if (error instanceof LayoutClientStaleError) return;
      throw error;
    }
    if (markSubmit) {
      this.#layoutSubmitMarked = true;
      performance.mark('kira:layout-submit-end');
      performance.measure(
        'kira:layout-submit',
        'kira:layout-submit-start',
        'kira:layout-submit-end',
      );
    }
    // Plan and layout publish together: a row never renders against a plan whose lanes are not yet
    // in `layout`.
    if (pending === undefined) {
      this.#publish(plan, layoutChunk);
      return;
    }
    if (this.#packed.pendingStore !== pending || pending.rowCount !== pendingRows) return;
    this.#packed.commitStaged(() => this.#publish(plan, layoutChunk));
  }

  async rebuildOrder(): Promise<void> {
    await this.#rebuildLayout();
  }

  async #applyChunk(chunk: StreamChunkOf<'graph.stream'>): Promise<void> {
    const range = await this.#packed.applyChunk(chunk, {
      onReset: () => {
        this.#layoutPending = false;
        this.#resetLayout();
      },
      onCorrupted: () => {
        // Runs detached: awaited, its failure would reject into the old stream's finished queue and
        // reach no one.
        const repoId = this.#repoId;
        if (!repoId) return;
        this.openStream(repoId, 0).catch((error: unknown) => {
          if (error instanceof TransportError && error.code === 'cancelled') return;
          logError('graphView', 're-open after a corrupted chunk failed', error);
          this.#failCorrupted();
        });
      },
      onUnrecoverable: () => this.#failCorrupted(),
    });
    if (!range) return; // corrupted — already re-opening from row 0, nothing to lay out
    this.streamFailure.value = undefined;
    if (range.staged && this.#packed.pendingStore === undefined) return; // still filling

    // Return without awaiting: the graph plane client grants the next chunk's credit after this
    // promise, so awaiting pipelines too many chunks per relayout.
    this.#queueLayoutRebuild();
  }

  /** Marks a relayout owed and starts a drain loop if none runs; one relayout covers the whole
   * store. */
  #queueLayoutRebuild(): void {
    this.#layoutPending = true;
    if (this.#layoutDraining) return; // an already-running drain picks it up on its next loop
    this.#layoutDrain = this.#drainLayoutRebuilds();
  }

  /** Relays out until no chunk landed during the last run, so a burst outpacing the worker
   * coalesces instead of one relayout per chunk. */
  async #drainLayoutRebuilds(): Promise<void> {
    this.#layoutDraining = true;
    try {
      while (this.#layoutPending) {
        this.#layoutPending = false;
        await this.#rebuildLayout();
      }
    } catch (error) {
      // `#applyChunk` does not await this loop: a `dispose()` racing a relayout has no caller to
      // hand the error to. Log, never rethrow.
      logError('graphView', '#drainLayoutRebuilds failed', error);
    } finally {
      this.#layoutDraining = false;
    }
  }

  dispose(): void {
    this.#abortController?.abort();
    this.#loadController?.abort();
    this.#layoutClient.dispose();
    this.#unsubscribeChanged();
    this.#unsubscribeLoading();
    this.#cancelAutoRefresh();
  }
}
