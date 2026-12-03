import { CommitStore } from '@kira/git-core';
import type { StreamChunkOf } from '@kira/git-ipc';
import { logError } from '@workbench/bridge/log';
import { markRaw, type ShallowRef, shallowRef } from 'vue';

export type ChunkSource = StreamChunkOf<'graph.stream'>['source'];

/** The row range a chunk appended, handed back so the caller can follow up (lane-layout
 *  submission; the review view ignores it). `undefined` when the chunk was corrupted and recovery
 *  already re-opened the stream: no range was applied. */
export interface AppliedChunkRange {
  readonly from: number;
  readonly to: number;
  /** The chunk went into the staging store of a staged restart, not the live one. */
  readonly staged?: true;
}

export interface ApplyChunkHooks {
  /** Called when a chunk triggers a restart-at-row-0 reset, before the reset runs, so the caller
   *  can clear what it layers on the store (the lane layout; `review.ts` omits this). Not called
   *  for a staged restart: the live store and layout stay valid until the swap. */
  readonly onReset?: () => void;
  /** Called instead of applying the chunk when `CommitStore.appendPacked` rejects it (out-of-order
   *  or duplicated: a corrupted stream). The caller re-opens its stream from row 0. */
  readonly onCorrupted: (error: unknown) => void | Promise<void>;
  /** Called instead of `onCorrupted` once a re-open failed the same way
   *  (`MAX_CONSECUTIVE_CORRUPTIONS`): the server resends the same bad chunk, so re-walking only
   *  loops. The caller surfaces an error state. */
  readonly onUnrecoverable: (error: unknown) => void;
}

/** Re-opens attempted for a corrupted chunk before giving up. */
const MAX_CONSECUTIVE_CORRUPTIONS = 1;

/**
 * Chunk-application core shared by `GraphViewState` and `ReviewSessionState`: the reset-on-`from: 0`
 * rule, the `appendPacked` call, corrupted-chunk recovery, and the reactive scalars `loadedRows`/
 * `remaining`/`exhausted`/`lastChunkSource`/`generation`. It owns a `CommitStore` and nothing else.
 * `GraphViewState` adds lane-layout submission via `ApplyChunkHooks.onReset`; the review view uses
 * no hook (a range walk draws no lanes).
 *
 * With `stageRestarts`, a restart-at-row-0 chunk leaves the live store alone and starts a staging
 * store that receives that chunk and the rest. Staging is ready once it holds as many rows as the
 * live store did, the chunk reports the history exhausted, or `finishStaging()` says the stream
 * ended (a shrunk history). `commitStaged()` then swaps it in one step, so the list never passes
 * through empty.
 *
 * `store` is `markRaw`'d; only the scalars are reactive. **`generation` makes a reset visible**:
 * after rows are dropped and re-walked, `loadedRows` may land on the same number, so consumers
 * caching anything derived from the store invalidate on `generation`.
 */
export class PackedStreamState {
  readonly store: CommitStore;
  readonly loadedRows: ShallowRef<number> = shallowRef(0);
  readonly remaining: ShallowRef<number> = shallowRef(0);
  readonly exhausted: ShallowRef<boolean> = shallowRef(false);
  readonly lastChunkSource: ShallowRef<ChunkSource | undefined> = shallowRef(undefined);
  readonly generation: ShallowRef<number> = shallowRef(0);
  /** Corrupted chunks since the last good one; bounds the re-open loop. */
  #corruptions = 0;
  readonly #stageRestarts: boolean;
  #staging: CommitStore | undefined;
  #stagingTarget = 0;
  #stagingReady = false;
  /** The scalars of the latest staged chunk, applied when staging commits. */
  #stagedScalars: { remaining: number; exhausted: boolean; source: ChunkSource } | undefined;

  constructor(options: { readonly stageRestarts?: boolean } = {}) {
    this.store = markRaw(new CommitStore());
    this.#stageRestarts = options.stageRestarts ?? false;
  }

  /** The staged history once it is complete enough to replace the live one; `undefined` while it
   *  still streams in (or when no restart is staged). */
  get pendingStore(): CommitStore | undefined {
    return this.#stagingReady ? this.#staging : undefined;
  }

  /** The stream ended: whatever staging holds is the whole history. Returns whether a staged
   *  history now waits to be committed. */
  finishStaging(): boolean {
    if (this.#staging === undefined) return false;
    this.#stagingReady = true;
    return true;
  }

  discardStaging(): void {
    this.#staging = undefined;
    this.#stagingReady = false;
    this.#stagedScalars = undefined;
  }

  /** Moves the ready staging store into the live one and applies the last chunk's scalars.
   *  `publish` runs after the swap and before `generation` bumps, so a synchronous `generation`
   *  watcher never sees a plan longer than the store. */
  commitStaged(publish: () => void): void {
    const staging = this.#staging;
    if (staging === undefined || !this.#stagingReady) return;
    const scalars = this.#stagedScalars;
    this.discardStaging();
    this.store.replaceWith(staging);
    this.loadedRows.value = this.store.rowCount;
    if (scalars) {
      this.remaining.value = scalars.remaining;
      this.exhausted.value = scalars.exhausted;
      this.lastChunkSource.value = scalars.source;
    }
    publish();
    this.generation.value++;
  }

  /** Clears every loaded row and bumps `generation`. Callable directly (`review.ts` resets on every
   *  `setTarget`/`setBase`); `applyChunk` calls it on a restart-at-zero chunk. */
  reset(): void {
    this.#corruptions = 0;
    this.discardStaging();
    this.#clear();
  }

  #clear(): void {
    this.store.clear();
    this.loadedRows.value = 0;
    this.remaining.value = 0;
    this.exhausted.value = false;
    this.lastChunkSource.value = undefined;
    this.generation.value++;
  }

  async applyChunk(
    chunk: StreamChunkOf<'graph.stream'>,
    hooks: ApplyChunkHooks,
  ): Promise<AppliedChunkRange | undefined> {
    if (chunk.from === 0 && this.store.rowCount > 0) {
      if (this.#stageRestarts) {
        this.#staging = new CommitStore();
        this.#stagingTarget = this.store.rowCount;
        this.#stagingReady = false;
      } else {
        hooks.onReset?.();
        this.#clear();
      }
    }

    const staging = this.#staging;
    try {
      (staging ?? this.store).appendPacked(chunk.commits);
    } catch (error) {
      // Corrupted stream: log and let the caller re-open from row 0 rather than leave an unhandled
      // rejection and a half-populated list.
      this.discardStaging();
      this.#corruptions++;
      if (this.#corruptions > MAX_CONSECUTIVE_CORRUPTIONS) {
        logError('packedStream', 'appendPacked failed again, giving up', error);
        hooks.onUnrecoverable(error);
        return undefined;
      }
      logError('packedStream', 'appendPacked failed, re-opening from row 0', error);
      await hooks.onCorrupted(error);
      return undefined;
    }
    this.#corruptions = 0;

    if (staging !== undefined) {
      this.#stagedScalars = {
        remaining: chunk.remaining,
        exhausted: chunk.exhausted,
        source: chunk.source,
      };
      if (staging.rowCount >= this.#stagingTarget || chunk.exhausted) this.#stagingReady = true;
      return { from: chunk.commits.from, to: chunk.commits.to, staged: true };
    }

    this.loadedRows.value = this.store.rowCount;
    this.remaining.value = chunk.remaining;
    this.exhausted.value = chunk.exhausted;
    this.lastChunkSource.value = chunk.source;
    return { from: chunk.commits.from, to: chunk.commits.to };
  }

  /** Terminal state from a `graph.status` request after a load's resync re-stream. Not a chunk, so
   *  not folded into `applyChunk` (reset-on-`from === 0` does not apply). Closes the zero-chunk
   *  hole: a re-stream emitting nothing (the client holds every row) never calls `applyChunk`, so
   *  `exhausted`/`remaining` would stay at the last chunk's values. */
  applyStatus(remaining: number, exhausted: boolean): void {
    this.remaining.value = remaining;
    this.exhausted.value = exhausted;
  }
}
