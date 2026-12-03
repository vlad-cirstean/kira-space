import { CommitStore } from '@kira/git-core';
import type { StreamChunkOf } from '@kira/git-ipc';
import { logError } from '@workbench/bridge/log';
import { markRaw, type ShallowRef, shallowRef } from 'vue';

export type ChunkSource = StreamChunkOf<'graph.stream'>['source'];

/** `undefined` when a corrupted chunk already re-opened the stream. */
export interface AppliedChunkRange {
  readonly from: number;
  readonly to: number;
  readonly staged?: true;
}

export interface ApplyChunkHooks {
  /** Runs before a row-0 reset so the caller clears what it layers on the store; skipped for a
   * staged restart. */
  readonly onReset?: () => void;
  /** Runs instead of applying a chunk `appendPacked` rejects (out of order or duplicate); the
   * caller re-opens from row 0. */
  readonly onCorrupted: (error: unknown) => void | Promise<void>;
  readonly onUnrecoverable: (error: unknown) => void;
}

const MAX_CONSECUTIVE_CORRUPTIONS = 1;

/** Chunk core for `GraphViewState` and `ReviewSessionState`. With `stageRestarts`, a row-0
 * restart fills a staging store swapped in by `commitStaged()`. */
export class PackedStreamState {
  readonly store: CommitStore;
  readonly loadedRows: ShallowRef<number> = shallowRef(0);
  readonly remaining: ShallowRef<number> = shallowRef(0);
  readonly exhausted: ShallowRef<boolean> = shallowRef(false);
  readonly lastChunkSource: ShallowRef<ChunkSource | undefined> = shallowRef(undefined);
  readonly generation: ShallowRef<number> = shallowRef(0);
  #corruptions = 0;
  readonly #stageRestarts: boolean;
  #staging: CommitStore | undefined;
  #stagingTarget = 0;
  #stagingReady = false;
  #stagedScalars: { remaining: number; exhausted: boolean; source: ChunkSource } | undefined;

  constructor(options: { readonly stageRestarts?: boolean } = {}) {
    this.store = markRaw(new CommitStore());
    this.#stageRestarts = options.stageRestarts ?? false;
  }

  /** `undefined` while it still streams in or when no restart is staged. */
  get pendingStore(): CommitStore | undefined {
    return this.#stagingReady ? this.#staging : undefined;
  }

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

  /** `publish` runs after the swap, before `generation` bumps, so a synchronous watcher never
   * sees a plan longer than the store. */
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

  /** `review.ts` resets on every `setTarget`/`setBase`; `applyChunk` calls it on a
   * restart-at-zero chunk. */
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
      // Corrupted stream: re-open from row 0 instead of an unhandled rejection.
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

  /** A re-stream emitting nothing never calls `applyChunk`, which would leave
   * `exhausted`/`remaining` stale. */
  applyStatus(remaining: number, exhausted: boolean): void {
    this.remaining.value = remaining;
    this.exhausted.value = exhausted;
  }
}
