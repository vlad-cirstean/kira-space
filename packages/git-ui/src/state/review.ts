import type { BaseResolution, CommitRange, FileChange, ReviewFileStatus } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { errorText } from '@workbench/bridge/codedError';
import { type Ref, type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';
import { DetailState } from './detail.ts';
import { createDetailActions, type DetailActions } from './detailActions.ts';
import { createAnnouncementRef } from './liveAnnouncements.ts';
import { PackedStreamState } from './packedStream.ts';

/**
 * The sidebar review view's state machine:
 *
 * ```
 * idle ──setTarget(branch)──> resolving ──> ask | unrelated | empty | listing
 *                                                ^                      |
 *                                                └──── setBase ─────────┘
 * ```
 *
 * Composes `PackedStreamState` with no `onReset` hook: a range walk draws no lanes. Every request is
 * supersede-and-verify, as `DetailState`: a response checks its branch/base is still current before
 * committing, because an abort racing a resolution can still resolve.
 */
export type ReviewPhase =
  | 'idle'
  | 'resolving'
  | 'ask'
  | 'unrelated'
  | 'empty'
  | 'listing'
  | 'error';

export interface ReviewExpansion {
  readonly detail: DetailState;
  readonly actions: DetailActions;
}

/** The cold-bootstrap arm, from `main.ts`'s `MountOptions.target` to `ReviewView.vue`'s `target` prop. Lives
 *  in a plain `.ts` module because a Vue SFC's `<script setup>` shim has no named type exports, so
 *  `main.ts`/`index.ts` could not import it from `ReviewView.vue`. */
export interface ReviewTarget {
  readonly repoId: string;
  readonly branch: string;
  /** Compared against instead of the detected base (resolution reason `override`). */
  readonly base?: string;
  /** Pane to open on; default is the Commits pane. */
  readonly pane?: ReviewPane;
}

/** "The outcome or the count changed" (mid-review `refsChanged`): compares which base (and range shape)
 *  applies and, when both are `ready`, the commit count. `reason` is not compared: the same base
 *  re-detected via a different reason (e.g. an upstream now matching the default branch) is not banner-worthy. */
function resolutionsDiffer(a: BaseResolution, b: BaseResolution): boolean {
  if (a.base !== b.base) return true;
  if (a.range.kind !== b.range.kind) return true;
  if (a.range.kind === 'ready' && b.range.kind === 'ready') {
    return a.range.commitCount !== b.range.commitCount;
  }
  return false;
}

/** Which of the review sidebar's three panes shows: a segmented control in the header, reset to
 *  'commits' by `setTarget`/`setBase`. */
export type ReviewPane = 'commits' | 'files' | 'comments';

export class ReviewSessionState {
  readonly phase: ShallowRef<ReviewPhase> = shallowRef('idle');
  readonly repoId: ShallowRef<string | undefined> = shallowRef(undefined);
  readonly branch: ShallowRef<string | undefined> = shallowRef(undefined);
  readonly resolution: ShallowRef<BaseResolution | undefined> = shallowRef(undefined);
  readonly pane: ShallowRef<ReviewPane> = shallowRef('commits');
  readonly resolveError: ShallowRef<string | undefined> = shallowRef(undefined);
  readonly isLoadingMore: ShallowRef<boolean> = shallowRef(false);
  /** A row stream is open: its chunks are still arriving. Kept-state restores wait on it. */
  readonly streaming: ShallowRef<boolean> = shallowRef(false);
  /** A background re-resolve found the outcome or count changed. Never applied automatically:
   *  only `acknowledgeStaleReview()` acts on it. */
  readonly staleReview: ShallowRef<boolean> = shallowRef(false);
  /** One shared announcement feeding one live region (`liveAnnouncements.ts`'s own precedent) —
   *  every expanded row's `DetailActions` writes here rather than each owning its own region. */
  readonly announcement: Ref<string> = createAnnouncementRef();
  readonly expandedShas: ShallowRef<ReadonlySet<string>> = shallowRef(new Set());
  /** The row-level action bundle, one per targeted session, not per expanded row: every bundle closed over
   *  `repoId` alone, so N bundles were N identical closures. `undefined` until `setTarget` (a collapsed row's
   *  "Open all changes" read its bundle off `expansionFor(sha)`, `undefined` before expansion). Set by
   *  `setTarget`, cleared by `clearTarget`. */
  readonly rowActions: ShallowRef<DetailActions | undefined> = shallowRef(undefined);

  readonly #packed: PackedStreamState;
  readonly #bridge: BridgeClient;
  readonly #expansions = new Map<string, ReviewExpansion>();
  readonly #unsubscribeChanged: () => void;
  #resolveController: AbortController | undefined;
  #streamController: AbortController | undefined;
  #loadController: AbortController | undefined;
  #checkController: AbortController | undefined;
  /** Bumped by every `setTarget`/`setBase`/`dispose` (`swapBaseAndBranch` bumps it twice): `#checkForChange`'s
   *  session-identity guard beside `resolution`'s object identity. A background re-resolve started before one
   *  of those must never apply, or flag a banner for, a comparison the user has moved past. */
  #sessionGeneration = 0;
  /** The base in effect: `undefined` until a `ready`/`unrelated`/`empty` resolution lands (never set for
   *  `reason: "none"`). Differs from `resolution.value.base` in being what `loadMore`/re-open/the background
   *  check reuse, so an override survives a background re-check. */
  #base: string | undefined;
  #pendingResolution: BaseResolution | undefined;

  readonly #autoApply: boolean;

  /** `autoApply`: apply a changed background resolution at once instead of raising the banner, for a
   *  locked window with no Commits pane to show it in. */
  constructor(bridge: BridgeClient, opts: { autoApply?: boolean } = {}) {
    this.#bridge = bridge;
    this.#autoApply = opts.autoApply ?? false;
    this.#packed = new PackedStreamState();
    this.#unsubscribeChanged = bridge.on('repo.changed', (event) => {
      if (event.kind !== 'refsChanged') return;
      if (this.repoId.value !== event.repoId) return;
      if (this.phase.value === 'idle' || this.phase.value === 'resolving') return;
      void this.#checkForChange();
    });
  }

  get store(): PackedStreamState['store'] {
    return this.#packed.store;
  }

  get loadedRows(): ShallowRef<number> {
    return this.#packed.loadedRows;
  }

  get remaining(): ShallowRef<number> {
    return this.#packed.remaining;
  }

  get exhausted(): ShallowRef<boolean> {
    return this.#packed.exhausted;
  }

  get generation(): ShallowRef<number> {
    return this.#packed.generation;
  }

  /** Targets a new branch — aborts everything in flight, clears rows and expansions, and
   *  requests `review.resolveBase` with no override. The entry point for all three of the
   *  "how the view learns which branch to review" arms: a cold bootstrap target, a
   *  `review.target` push, and the palette's own branch picker once it has one to hand over. */
  async setTarget(
    repoId: string,
    branch: string,
    open?: { readonly base?: string; readonly pane?: ReviewPane },
  ): Promise<void> {
    this.#sessionGeneration++;
    this.#abortAll();
    this.#clearExpansions();
    this.#packed.reset();
    this.repoId.value = repoId;
    this.rowActions.value = this.#createRowActions(repoId);
    this.branch.value = branch;
    this.#base = undefined;
    this.resolution.value = undefined;
    this.resolveError.value = undefined;
    this.staleReview.value = false;
    this.#pendingResolution = undefined;
    this.pane.value = open?.pane ?? 'commits';
    this.phase.value = 'resolving';
    await this.#resolve(repoId, branch, open?.base);
  }

  /** The header's swap button — re-targets the session through the two RPCs it
   *  already has, the same two-round-trip sequence a manual re-pick-then-override would already
   *  produce. Only meaningful once a `ready` comparison exists (a `null` base has nothing to
   *  swap in); a no-op otherwise. */
  async swapBaseAndBranch(): Promise<void> {
    const repoId = this.repoId.value;
    const branch = this.branch.value;
    const resolution = this.resolution.value;
    if (!repoId || !branch) return;
    if (resolution?.range.kind !== 'ready' || resolution.base === null) return;
    const oldBase = resolution.base;
    await this.setTarget(repoId, oldBase);
    await this.setBase(branch);
  }

  /** Back to branch selection: mirrors `setTarget`'s resets but sets `phase.value = 'idle'` and clears
   *  `branch.value` to `undefined` (the one field `setTarget` never touches), making the template's
   *  `v-else-if="!review.branch.value"` true again. `repoId.value` stays: the user is still browsing the same repo. */
  clearTarget(): void {
    this.#abortAll();
    this.#clearExpansions();
    this.#packed.reset();
    this.#base = undefined;
    this.resolution.value = undefined;
    this.resolveError.value = undefined;
    this.staleReview.value = false;
    this.#pendingResolution = undefined;
    this.pane.value = 'commits';
    this.phase.value = 'idle';
    this.branch.value = undefined;
    this.rowActions.value = undefined;
  }

  /** The header picker's override: re-resolves with an explicit base, the same request shape a detected
   *  base gets, so a user-chosen base is checked (`merge-base`, `rev-list --count`), not trusted blind. */
  async setBase(base: string): Promise<void> {
    const repoId = this.repoId.value;
    const branch = this.branch.value;
    if (!repoId || !branch) return;
    this.#sessionGeneration++;
    this.#resolveController?.abort();
    this.#streamController?.abort();
    this.#loadController?.abort();
    this.#checkController?.abort();
    this.#clearExpansions();
    this.#packed.reset();
    this.resolveError.value = undefined;
    this.staleReview.value = false;
    this.#pendingResolution = undefined;
    this.pane.value = 'commits';
    this.phase.value = 'resolving';
    await this.#resolve(repoId, branch, base);
  }

  /** The Files/Commits segmented control's setter. */
  setPane(pane: ReviewPane): void {
    this.pane.value = pane;
  }

  /** "Load more": pages the review walk, then re-opens the stream as `GraphViewState.loadMore` does (the
   *  same two-round-trip contract, with a `range` param on both requests). */
  async loadMore(pages = 1): Promise<void> {
    const repoId = this.repoId.value;
    const branch = this.branch.value;
    const base = this.#base;
    if (!repoId || !branch || base === undefined || this.isLoadingMore.value) return;
    const range: CommitRange = { base, branch };
    const controller = new AbortController();
    this.#loadController = controller;
    this.isLoadingMore.value = true;
    try {
      await this.#bridge.request('graph.loadMore', { repoId, pages, range }, controller.signal);
    } catch (error) {
      if (!(error instanceof TransportError && error.code === 'cancelled')) throw error;
    } finally {
      try {
        if (this.repoId.value === repoId && this.branch.value === branch && this.#base === base) {
          await this.#open(repoId, branch, base);
        }
      } finally {
        if (this.#loadController === controller) this.#loadController = undefined;
        this.isLoadingMore.value = false;
      }
    }
  }

  /** The "comparison has changed" banner's click handler: applies the resolution the background check
   *  found and re-walks. The only path by which a mid-review `refsChanged` changes the screen. */
  async acknowledgeStaleReview(): Promise<void> {
    const repoId = this.repoId.value;
    const branch = this.branch.value;
    const pending = this.#pendingResolution;
    if (!repoId || !branch || !pending) return;
    this.staleReview.value = false;
    this.#pendingResolution = undefined;
    await this.#applyFresh(repoId, branch, pending);
  }

  async #applyFresh(repoId: string, branch: string, fresh: BaseResolution): Promise<void> {
    this.#abortAll();
    this.#clearExpansions();
    this.#packed.reset();
    this.resolution.value = fresh;
    this.#base = fresh.base ?? undefined;
    await this.#applyResolution(repoId, branch, fresh);
  }

  /** Re-checks the resolution now (window focus); a change follows `autoApply`. */
  checkNow(): void {
    if (this.phase.value === 'idle' || this.phase.value === 'resolving') return;
    void this.#checkForChange();
  }

  /** Expands a row: first expansion fetches `commit.detail`; later re-expansion reuses the live
   *  `DetailState` (fetched on first expansion, kept for the session). No-op with no active repo. */
  expand(sha: string): void {
    const repoId = this.repoId.value;
    const actions = this.rowActions.value;
    if (!repoId || !actions) return;
    if (this.expandedShas.value.has(sha)) return;
    this.expandedShas.value = new Set(this.expandedShas.value).add(sha);
    if (!this.#expansions.has(sha)) {
      const detail = new DetailState(this.#bridge);
      detail.setRepoId(repoId);
      this.#expansions.set(sha, { detail, actions });
      detail.select(sha);
    }
  }

  /** Collapses a row without discarding its `DetailState` — re-expanding does not re-fetch. */
  collapse(sha: string): void {
    if (!this.expandedShas.value.has(sha)) return;
    const next = new Set(this.expandedShas.value);
    next.delete(sha);
    this.expandedShas.value = next;
  }

  toggle(sha: string): void {
    if (this.expandedShas.value.has(sha)) this.collapse(sha);
    else this.expand(sha);
  }

  expansionFor(sha: string): ReviewExpansion | undefined {
    return this.#expansions.get(sha);
  }

  async #resolve(repoId: string, branch: string, base: string | undefined): Promise<void> {
    this.#resolveController?.abort();
    const controller = new AbortController();
    this.#resolveController = controller;
    const stillCurrent = (): boolean =>
      this.repoId.value === repoId && this.branch.value === branch;
    try {
      const result = await this.#bridge.request(
        'review.resolveBase',
        { repoId, branch, ...(base !== undefined ? { base } : {}) },
        controller.signal,
      );
      if (!stillCurrent()) return;
      this.resolution.value = result;
      this.#base = result.base ?? undefined;
      await this.#applyResolution(repoId, branch, result);
    } catch (error) {
      if (error instanceof TransportError && error.code === 'cancelled') return;
      if (!stillCurrent()) return;
      this.phase.value = 'error';
      this.resolveError.value = errorText(error);
    } finally {
      if (this.#resolveController === controller) this.#resolveController = undefined;
    }
  }

  async #applyResolution(repoId: string, branch: string, result: BaseResolution): Promise<void> {
    switch (result.range.kind) {
      case 'ask':
        this.phase.value = 'ask';
        return;
      case 'unrelated':
        this.phase.value = 'unrelated';
        return;
      case 'empty':
        this.phase.value = 'empty';
        return;
      case 'ready': {
        this.phase.value = 'listing';
        const base = result.base;
        if (base !== null) await this.#open(repoId, branch, base);
        return;
      }
    }
  }

  /** `resumeThroughRow` defaults to the session's loaded row count, as `GraphViewState.openStream`:
   *  `loadMore`'s re-open must resume past what it applied, not restart the ranged walk from row 0. A fresh
   *  open (`setTarget`/`setBase`/`acknowledgeStaleReview`, each after `#packed.reset()`) passes the default
   *  (0, nothing loaded). `#applyChunk`'s corrupted-stream recovery passes 0 explicitly, the same
   *  distrust-everything restart `GraphViewState` uses. */
  async #open(
    repoId: string,
    branch: string,
    base: string,
    resumeThroughRow: number = this.#packed.loadedRows.value,
  ): Promise<void> {
    this.#streamController?.abort();
    const controller = new AbortController();
    this.#streamController = controller;
    this.streaming.value = true;
    const range: CommitRange = { base, branch };
    try {
      await this.#bridge.stream(
        'graph.stream',
        { repoId, range, resumeThroughRow },
        (chunk) => this.#applyChunk(repoId, branch, base, chunk),
        controller.signal,
      );
    } finally {
      if (this.#streamController === controller) {
        this.#streamController = undefined;
        this.streaming.value = false;
      }
    }
  }

  async #applyChunk(
    repoId: string,
    branch: string,
    base: string,
    chunk: Parameters<PackedStreamState['applyChunk']>[0],
  ): Promise<void> {
    await this.#packed.applyChunk(chunk, {
      onCorrupted: () => {
        if (this.repoId.value === repoId && this.branch.value === branch && this.#base === base) {
          // Distrust everything and restart from row 0 — the same recovery GraphViewState's own
          // onCorrupted uses, not the default (current loadedRows), since what's already applied
          // is exactly what a corrupted chunk casts doubt on. Detached so a failure of the
          // re-open is not swallowed by this (finished) stream's queue.
          this.#open(repoId, branch, base, 0).catch((error: unknown) => {
            if (error instanceof TransportError && error.code === 'cancelled') return;
            this.#failStream(repoId, branch, base, error);
          });
        }
      },
      onUnrecoverable: (error) => this.#failStream(repoId, branch, base, error),
    });
  }

  #failStream(repoId: string, branch: string, base: string, error: unknown): void {
    if (this.repoId.value !== repoId || this.branch.value !== branch || this.#base !== base) return;
    this.phase.value = 'error';
    this.resolveError.value = errorText(error);
  }

  async #checkForChange(): Promise<void> {
    const repoId = this.repoId.value;
    const branch = this.branch.value;
    const current = this.resolution.value;
    if (!repoId || !branch || !current) return;
    // A `setTarget`/`setBase` landing while this request is in flight must not let this resolve's now-stale
    // result flag a banner or (via a superseded `#pendingResolution`) apply on click. The session token
    // catches a target/base change; `current`'s object identity is the narrower guard (`setBase` assigns a
    // new object on the same repoId/branch, which the token already covers) and matches "supersede and verify".
    const generation = this.#sessionGeneration;
    this.#checkController?.abort();
    const controller = new AbortController();
    this.#checkController = controller;
    try {
      const fresh = await this.#bridge.request(
        'review.resolveBase',
        { repoId, branch, ...(this.#base !== undefined ? { base: this.#base } : {}) },
        controller.signal,
      );
      if (generation !== this.#sessionGeneration) return;
      if (this.resolution.value !== current) return;
      if (this.repoId.value !== repoId || this.branch.value !== branch) return;
      if (!resolutionsDiffer(current, fresh)) return;
      if (this.#autoApply) {
        await this.#applyFresh(repoId, branch, fresh);
        return;
      }
      this.#pendingResolution = fresh;
      this.staleReview.value = true;
    } catch (error) {
      if (error instanceof TransportError && error.code === 'cancelled') return;
      // A background check nobody asked for failing is not itself surfaced — the view stays
      // exactly as it was, silently, until the next `refsChanged` tries again.
    } finally {
      if (this.#checkController === controller) this.#checkController = undefined;
    }
  }

  // Not a hand-built duplicate of `createDetailActions` (`detailActions.ts`): every method closed over
  // the same fixed `repoId` and never passed `fallbackSha` (stash-only), so sharing is safe.
  #createRowActions(repoId: string): DetailActions {
    return createDetailActions(
      this.#bridge,
      (text) => {
        this.announcement.value = text;
      },
      () => repoId,
    );
  }

  #clearExpansions(): void {
    for (const { detail } of this.#expansions.values()) detail.dispose();
    this.#expansions.clear();
    this.expandedShas.value = new Set();
  }

  #abortAll(): void {
    this.#resolveController?.abort();
    this.#streamController?.abort();
    this.#loadController?.abort();
    this.#checkController?.abort();
  }

  dispose(): void {
    this.#sessionGeneration++;
    this.#abortAll();
    this.#clearExpansions();
    this.#unsubscribeChanged();
  }
}

/** What a host gets from `onReviewApi`: open a file's diff, and walk the list in its shown order. */
export interface ReviewApi {
  selectFile(path: string): void;
  /** Moves the list cursor to a file the host already shows; opens nothing. Unlisted paths are ignored. */
  revealFile(section: 'committed' | 'working', path: string): void;
  /** The path after/before `path` in the list as shown (tree order or flat, filter applied), or
   *  null at either end or when `path` is not listed. */
  adjacentFile(path: string, dir: 'next' | 'previous'): string | null;
  /** Every committed list path, unfiltered; reactive. */
  committedPaths(): readonly string[];
  /** Re-reads the file list and re-checks the base: for a host that may have missed a ref event. */
  refresh(): void;
}

/** Uncommitted changes a host shows under the committed list (review window), reviewed apart from
 *  the committed ones. `onOpen` opens the host's own diff for the path. */
export interface ReviewWorkingSection {
  readonly files: readonly FileChange[];
  readonly reviewStates: ReadonlyMap<string, ReviewFileStatus>;
  onOpen(path: string, pinned: boolean): void;
  onToggleReviewed(path: string, reviewed: boolean): void;
  onToggleReviewedFolder(paths: readonly string[], reviewed: boolean): void;
}
