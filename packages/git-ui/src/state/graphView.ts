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

/**
 * UI-side half of cache/rehydration; every component reads this. `store` is the client's `CommitStore`,
 * fed one `graph.stream` chunk at a time via `appendPacked`. `CommitStore.appendPacked` throws if a
 * chunk does not start at the current row count, so ordering is checked there only.
 *
 * `store` and `layout` are `markRaw`'d, never reactive; only the scalars below are.
 *
 * `generation` makes a reset visible to the grid. When rows are dropped and re-walked from row 0,
 * `loadedRows` can land on the same number, and SlickGrid's row cache would keep showing the old
 * history. Consumers caching anything derived from the store invalidate on `generation`.
 *
 * Layout is driven from the append, not the render. After each chunk the whole list is laid out again
 * and `#publish` swaps `layout`, `plan` and `laneCount` in one synchronous step. `onPlanPublished` is
 * a plain subscribe/unsubscribe callback (like `BridgeClient.on`) so `CommitGrid.vue` repaints in that
 * step and this file stays ignorant of SlickGrid. Rows can be listed before their lanes exist: text
 * first, graph a frame later, which keeps the 300 ms first-paint budget reachable.
 */
export class GraphViewState {
  readonly store: CommitStore;
  readonly layout: LayoutStore;
  /** The plan `layout` was built for. Display rows move between plans in grouped mode, so a
   *  mismatch means every lane read from `layout` belongs to a different commit. */
  #layoutPlan: RowPlan;
  readonly loadedRows: ShallowRef<number>;
  readonly remaining: ShallowRef<number>;
  readonly exhausted: ShallowRef<boolean>;
  readonly lastChunkSource: ShallowRef<ChunkSource | undefined>;
  readonly laneCount: ShallowRef<number> = shallowRef(0);
  /** Current `RowPlan` (branch-grouped, or `identityRowPlan` with no `#order`). Translates between
   *  display rows (SlickGrid) and store rows (`CommitStore`/`SelectionState`). New object per publish. */
  readonly plan: ShallowRef<RowPlan> = shallowRef(identityRowPlan(0));
  readonly loading: ShallowRef<LoadingState> = shallowRef('idle');
  readonly generation: ShallowRef<number>;
  /** `revealSha` live-region text; `App.vue` forwards it. */
  readonly announcement: Ref<string> = createAnnouncementRef();
  /** The latest stream failure, for the visible banner (`FailureBanner.vue`); the live region
   *  keeps announcing through `announcement`. Cleared by the next good chunk and on `reset()`. */
  readonly streamFailure: ShallowRef<FailureNotice | undefined> = shallowRef(undefined);
  /** True for the duration of an auto-triggered `refresh()`. `App.vue` gates viewport restore and the
   *  refresh announcement on it: a background refresh must not move scroll or speak. */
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
  /** Bumped by `reset()`. `#runLoad` checks it before its post-request resync; a bump means the repo
   *  switched and the captured `repoId` is stale, so skip the resync rather than reopen the old stream. */
  #loadGeneration = 0;
  /** A chunk folded in since the last relayout started (`#queueLayoutRebuild`). */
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

  /** `order` is optional: a caller omitting it gets the identity plan. When given, `#rebuildLayout`
   *  rebuilds its plan on every call; `rebuildOrder()` explains why that is a method, not a watch. */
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
      // `worktreeChanged` (an index write) cannot change committed history — nothing to refresh.
      if (event.kind !== 'refsChanged') return;
      if (event.repoId !== this.#repoId) return;
      this.#scheduleAutoRefresh();
    });
    // Rule: a signal that arrives while a load-shaped operation is running (loadMore/loadAll/
    // revealSha/a manual refresh) is never dropped — once `loading` returns to idle, whatever
    // auto-refresh was deferred runs. This is what makes auto-refresh "always", not "usually".
    this.#unsubscribeLoading = watch(this.loading, (state) => {
      if (state !== 'idle' || !this.#autoRefreshPending) return;
      this.#autoRefreshPending = false;
      this.#scheduleAutoRefresh();
    });
  }

  /**
   * Opens `graph.stream` for `repoId`. `resumeThroughRow` defaults to the store's row count: a fresh
   * remount starts at 0, so the host replays every cached row ("rehydrates without re-running git"),
   * and a same-session reconnect resumes from N instead of refetching.
   *
   * Supersedes any open stream by aborting `#abortController`. A restart at row 0 streams into a
   * staging store; the list swaps to it once it holds as many rows as before or the stream ends.
   */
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
      // The plan lags the store by the in-flight relayout; going idle first would let the
      // viewport restore on `loading` -> 'idle' (App.vue) run against a plan that is too short.
      await this.#layoutDrain;
      if (this.#abortController === controller) {
        this.#abortController = undefined;
        if (this.loading.value === 'streaming') this.loading.value = 'idle';
      }
    }
  }

  /**
   * Loads `pages` more pages (default 1) for `LoadMoreButton.vue`. `graph.loadMore` reads pages into
   * the host's store without pushing rows; rows arrive by re-opening `graph.stream` from `loadedRows`,
   * answered from cache. Two round trips, because one stream kept open would span a webview
   * disposal the host cannot observe.
   *
   * Idempotent while loading, including during `loadAll()`'s loop, which calls this directly.
   */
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

  /** Loops `loadMore` until the host reports exhaustion (Alt-click). Appends progressively so the list
   *  stays live. `cancelLoad()` stops between pages; the page in flight completes and is kept. One
   *  `AbortController` spans the loop so a cancel reaches the page in flight. */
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
        // Terminate on a page that appended no rows, whatever `exhausted` says; otherwise a re-stream
        // that never reports exhausted spins forever repacking the whole history.
        if (this.loadedRows.value === before) break;
      }
    } finally {
      // `reset()` may have replaced `#loadController`; do not clobber the newer one.
      if (this.#loadController === controller) this.#loadController = undefined;
    }
  }

  /**
   * A tail search hit has `row` `-1` until this resolves it into a loaded row. Same loop shape as
   * `loadAll()` (one shared `AbortController`) but exits when the sha appears. `signal` is the
   * caller's; aborting it stops the loop between pages, and the page in flight completes and is kept.
   *
   * Returns `"cancelled"`, not `"notFound"`, when the signal stopped the loop, so a cancellation is not
   * reported as a missing commit. Also `"cancelled"` if another load is running or no repo is open.
   * Announces via `liveAnnouncements.ts`; see `composeRevealSearchHitAnnouncement` for why only
   * "loading" and "notFound" get text.
   */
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

  /**
   * Forces a full re-query bypassing every cache. `graph.refresh` only marks the host's session stale;
   * the re-walk happens on the `graph.stream` re-open that follows, whose first chunk (`from: 0`)
   * starts a staged restart. The old history stays until the new one is ready, then
   * `PackedStreamState.commitStaged` replaces it and bumps `generation`. Idempotent while refreshing.
   * Not cancellable (no cancel affordance), so it leaves `#loadController` alone.
   */
  async refresh(): Promise<void> {
    const repoId = this.#repoId;
    if (!repoId || this.loading.value !== 'idle') return;
    await this.#runLoad('refreshing', () => this.#bridge.request('graph.refresh', { repoId }));
  }

  /** Runs one load-shaped operation (`graph.loadMore`/`graph.refresh`) then the cache-only stream
   *  re-open, under one `loading` state. Each caller keeps its own idempotency check. The resync runs
   *  even on cancellation, so rows already read become visible. */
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
      // Cancelled mid-request: fall through to the resync below anyway, so whatever the host
      // already read before the abort lands on the client instead of being silently dropped.
    } finally {
      // A `reset()` landed mid-request; `repoId` is the old repo's. The new repo's `reset()` +
      // `openStream()` drives `loading`, so resyncing here would reopen the old stream over it. Skip.
      if (generation === this.#loadGeneration) {
        try {
          await this.openStream(repoId, this.loadedRows.value);
          // A re-stream that emits nothing never calls `#applyChunk`, leaving exhausted/remaining
          // stale (e.g. "Load the last 0"). `graph.status` answers it. A failed status call must not
          // mask the load's outcome or leave `loading` stuck, so catch and log.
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

  /** Aborts whichever of `loadMore`/`loadAll` is currently in flight. The resync each of them
   *  always performs in its `finally` (see `#runLoad`) is what keeps this a true
   *  cancel-and-keep-what-was-read rather than a cancel-and-lose-it. */
  cancelLoad(): void {
    this.#loadController?.abort();
  }

  /** Handler called synchronously inside every publish of `plan`, `layout` and `laneCount`.
   *  Returns an unsubscribe function. */
  onPlanPublished(handler: (plan: RowPlan) => void): () => void {
    this.#planListeners.add(handler);
    return () => this.#planListeners.delete(handler);
  }

  /** Clears every loaded row. Call before opening a stream for a newly selected repo, not on a fresh mount.
   *
   *  Aborts any in-flight `loadMore`/`loadAll`/`revealSha` and bumps `#loadGeneration`, so its
   *  `#runLoad` resync skips itself instead of reopening the old repo's stream over `openStream(newRepoId)`.
   *  Forces `loading` to `'idle'`: a superseded `#runLoad` leaves it alone, and `openStream` only flips
   *  `'idle'` to `'streaming'`. */
  reset(): void {
    this.#loadController?.abort();
    this.#loadController = undefined;
    this.#loadGeneration++;
    this.loading.value = 'idle';
    this.streamFailure.value = undefined;
    // `#layoutClient.reset()` turns a relayout in flight into a no-op `LayoutClientStaleError`, so a
    // running `#drainLayoutRebuilds` sees nothing pending and exits; a fresh one starts on the next chunk.
    this.#layoutPending = false;
    this.#resetLayout();
    this.#packed.reset();
    this.#cancelAutoRefresh();
  }

  /** The stream can no longer be trusted: announce, show the banner, and ask the host to log it
   *  (fire-and-forget; a failed report must never mask the failure itself). */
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

  /** Coalesces arrivals within `AUTO_REFRESH_COALESCE_MS` and enforces `AUTO_REFRESH_MIN_GAP_MS` since
   *  the last auto-refresh completed; one delay covers both. A pending timer absorbs further arrivals. */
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

  /** A backgrounded (hidden, kept-mounted) host defers auto-refresh: signals collapse into one
   *  pending run that starts when the host shows again. */
  setSuspended(suspended: boolean): void {
    this.#suspended = suspended;
    if (suspended || !this.#autoRefreshPending) return;
    this.#autoRefreshPending = false;
    this.#scheduleAutoRefresh();
  }

  async #runAutoRefresh(): Promise<void> {
    if (this.loading.value !== 'idle') {
      // Deferred, not dropped — the `loading` watcher above re-schedules the moment it clears.
      this.#autoRefreshPending = true;
      return;
    }
    this.autoRefreshing.value = true;
    try {
      // Nominally redundant (host already marked the walk stale), but `MarkRefresh`/`MarkStale` differ;
      // one refresh path is worth one extra ~1ms request.
      await this.refresh();
    } catch (error) {
      // No caller to hand a rejection to; log here, not in `refresh()`, so direct callers still see the throw.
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

  /** False in grouped mode when `plan` and `layout` differ (a collapse reset; rebuilds publish both
   *  together): `graphColumn.ts` then draws no lanes. Identity mode never moves rows, so an older layout stays valid. */
  get layoutCurrent(): boolean {
    return this.#order === undefined || this.#layoutPlan === this.plan.value;
  }

  #resetLayout(): void {
    this.#layoutClient.reset();
    this.#publish(identityRowPlan(0), undefined);
  }

  /** The one place `layout`, `#layoutPlan`, `plan` and `laneCount` change; the grid repaints inside it,
   *  so a click or scroll in the same task meets the new plan. `clear()` and `append()` share a
   *  synchronous block so `laneCount` never passes through 0. */
  #publish(plan: RowPlan, layoutChunk: LayoutChunk | undefined): void {
    this.layout.clear();
    if (layoutChunk) this.layout.append(layoutChunk);
    this.#layoutPlan = plan;
    this.plan.value = plan;
    this.laneCount.value = this.layout.laneCount;
    for (const listener of this.#planListeners) listener(plan);
  }

  /**
   * Rebuilds `#order`'s plan (identity plan if none) against the store's rows, projects it into
   * display-row coordinates, and lays out the whole visible list in one worker pass. Under display
   * order a new page's rows scatter into existing groups, so every plan-affecting change relays out
   * from scratch.
   *
   * Called from `#applyChunk` and from `rebuildOrder()` after `App.vue` mutates `#order`'s inputs.
   * `#order.rebuild()` is only called from here: one path from input change to rebuilt plan.
   */
  async #rebuildLayout(): Promise<void> {
    const pending = this.#packed.pendingStore;
    const source = pending ?? this.store;
    const pendingRows = source.rowCount;
    this.#order?.rebuild(source, this.generation.value);
    const plan = this.#order?.plan.value ?? identityRowPlan(source.rowCount);
    const input = projectLayoutInput(plan, source.layoutInput(0, source.rowCount));

    // Worker round trip of the first relayout only, so a first-paint miss is attributable to this hop.
    // Marked here because this `await` is the only place the round trip is isolated.
    const markSubmit = !this.#layoutSubmitMarked;
    if (markSubmit) performance.mark('kira:layout-submit-start');
    this.#layoutClient.reset(); // §5.3: every rebuild starts a fresh pass, never a resumed one
    let layoutChunk: LayoutChunk;
    try {
      layoutChunk = await this.#layoutClient.submit(input);
    } catch (error) {
      // A newer rebuild's own `reset()` (this method, re-entered) marked this submit stale —
      // that newer rebuild's own result is what should land, not this one. Nothing to apply.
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
    // Plan and layout publish together: a row never renders against a plan whose lanes are not
    // yet in `layout` (it drew an empty graph column for the whole stream otherwise).
    if (pending === undefined) {
      this.#publish(plan, layoutChunk);
      return;
    }
    // A chunk or a newer restart changed staging meanwhile; the rebuild it queued lays out the new one.
    if (this.#packed.pendingStore !== pending || pending.rowCount !== pendingRows) return;
    this.#packed.commitStaged(() => this.#publish(plan, layoutChunk));
  }

  /** `App.vue` entry after `#order.setTips`/`.toggleGroup`/`.setCollapseEnabled`. No-op without `#order`. */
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
        // The re-open aborts this stream's own controller (`openStream`), so nothing else from
        // the corrupted sequence is applied. It runs detached: awaited here, its failure would
        // reject into the old stream's already-finished queue and never reach anyone.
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

    // Return without awaiting the relayout: the graph plane client grants the next chunk's credit only
    // after this promise, so a fast return lets a 200k-row rehydration pipeline many wire chunks per relayout.
    this.#queueLayoutRebuild();
  }

  /** Marks a relayout owed and starts a drain loop if none runs. A relayout covers the whole store,
   *  so chunks folded in meanwhile need only this flag. */
  #queueLayoutRebuild(): void {
    this.#layoutPending = true;
    if (this.#layoutDraining) return; // an already-running drain picks it up on its next loop
    this.#layoutDrain = this.#drainLayoutRebuilds();
  }

  /** Relays out until no chunk landed during the last run; a burst outpacing the worker coalesces
   *  into as many relayouts as it had time for, not one per wire chunk. */
  async #drainLayoutRebuilds(): Promise<void> {
    this.#layoutDraining = true;
    try {
      while (this.#layoutPending) {
        this.#layoutPending = false;
        await this.#rebuildLayout();
      }
    } catch (error) {
      // `#applyChunk` does not await this loop, so a `dispose()` racing a relayout (worker torn down
      // mid-`submit`) has no caller to hand the error to. Log; never rethrow.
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
