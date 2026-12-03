/** The buffer layout comes first: it is what the IPC contract and the renderer must agree on, and the expensive part to change later. */

/**
 * The row range `CommitStore.layoutInput()` hands to `layoutAppend()`, plus the parent CSR slice. `parentOffsets` and
 * `parentRows` are the whole store's columns (absolute indices), not sliced to `[from, to)`: patching edges of an earlier
 * chunk needs resolved parents outside the new range.
 */
export interface LayoutInput {
  readonly from: number;
  readonly to: number;
  readonly parentOffsets: Uint32Array;
  readonly parentRows: Int32Array;
  /** From `CommitStore.appendPage()`'s `AppendResult` — slots that just became resolvable. */
  readonly resolvedParentSlots: Uint32Array;
}

/**
 * One edge record's field offsets within an `EDGE_STRIDE`-wide slice of `LayoutChunk.edges`: one interleaved `Uint32Array`,
 * not six parallel arrays, so one transfer and a frame scan reads adjacent words.
 */
export const EDGE_STRIDE = 6;
export const EDGE_FROM_ROW = 0;
export const EDGE_TO_ROW = 1;
export const EDGE_FROM_LANE = 2;
export const EDGE_TO_LANE = 3;
export const EDGE_COLOR = 4;
/**
 * The lane the edge occupies on its pass-through rows: set once at append, never patched (convergence rewrites
 * `EDGE_TO_LANE` only), so a branch-out edge that later converges keeps its own lane.
 */
export const EDGE_RUN_LANE = 5;

/**
 * A real terminal state: an edge to a parent outside the loaded range (or below a shallow-clone boundary) keeps it, and the
 * renderer draws it running off the bottom. `0xffffffff`, not `-1`, keeps every edge field unsigned.
 */
export const UNRESOLVED_ROW = 0xffffffff;

/** One patch record's field offsets within a `PATCH_STRIDE`-wide slice of
 *  `LayoutChunk.patches`/`BuiltEdges.patches` — `(globalEdgeIndex, toRow, toLane)`. */
export const PATCH_STRIDE = 3;
export const PATCH_EDGE_INDEX = 0;
export const PATCH_TO_ROW = 1;
export const PATCH_TO_LANE = 2;
/**
 * Sentinel for a patch record's `toRow` or `toLane` slot that this record does not patch. Reuses `UNRESOLVED_ROW`'s bit
 * pattern: it is never a legitimate resolved row or lane, and a patch never sets `toRow` back to it, so the meanings never collide.
 */
export const PATCH_UNCHANGED = 0xffffffff;

export interface LayoutChunk {
  readonly from: number;
  readonly to: number;
  /** One entry per row in `[from, to)`, indexed `row - from`. */
  readonly laneOf: Uint32Array;
  readonly colorOf: Uint32Array;
  /** `EDGE_STRIDE`-wide records, sorted by `fromRow` ascending. */
  readonly edges: Uint32Array;
  /**
   * CSR into `edges`: `edgeIndex[row - from]` is the first edge starting at `row`; length `(to - from) + 1`. Finds the edges
   * touching a visible window in O(1).
   */
  readonly edgeIndex: Uint32Array;
  /**
   * `PATCH_STRIDE`-wide `(globalEdgeIndex, toRow, toLane)` records correcting an edge of an earlier chunk, so Load more fixes
   * the previous page without re-laying it out. `toRow` and `toLane` each carry `PATCH_UNCHANGED` when not patched, so a
   * parent-page resolution and a lane convergence share one record shape and applier loop. Empty when nothing outside the chunk was patched.
   */
  readonly patches: Uint32Array;
  /** High-water mark of lanes allocated by the pass — lets a consumer size the graph column
   *  without scanning. */
  readonly laneCount: number;
  /**
   * The largest `toRow - fromRow` over the chunk's edges: how far above a visible window the renderer must look back for a long
   * edge passing through.
   */
  readonly maxEdgeSpan: number;
  /** Every distinct `ArrayBuffer` backing this chunk's typed arrays, exactly once — what
   *  `postMessage(chunk, { transfer })` (or `structuredClone`) is handed. */
  readonly transfer: readonly ArrayBuffer[];
}

/**
 * Opaque outside `core/graph/*`: structured-clone-safe data with the open-lane state, pending (parent not loaded) map, next
 * colour counter and next row: all `layoutAppend()` needs to resume at a page boundary. Returned, not module state, so two
 * repositories' layouts never mix.
 */
export interface LayoutFrontier {
  readonly nextRow: number;
  /**
   * High-water mark of lanes allocated across every chunk this frontier descends from, so a later chunk's `laneCount` is never
   * smaller than an earlier one's even if lanes closed.
   */
  readonly laneCount: number;
  /** `openLanes[lane]` = the row that lane is waiting for, or one of the two sentinels below.
   *  Index is the lane number; a closed lane's slot is reused by a later `LANE_EMPTY` claim. */
  readonly openLanes: readonly number[];
  /** Colour assigned to each currently-open lane, parallel to `openLanes`; meaningless where
   *  the lane is `LANE_EMPTY`. */
  readonly laneColors: readonly number[];
  /**
   * The global edge index of the edge that last set `openLanes[lane]` to a real row (not `LANE_PENDING`), parallel to
   * `openLanes` and `laneColors`; `-1` where none (empty or still pending). Lets convergence discovery (`lanes.ts`) patch the
   * edge, not just the lane, once a second lane expects the same row; see that module for why this is only decidable at the shared target row.
   */
  readonly laneEdge: readonly number[];
  readonly colorState: ColorState;
  /**
   * The next number in the one global edge sequence (every chunk numbers edges from 0 together), so a later chunk's patch can
   * name an edge in an earlier chunk's `edges`; the reassembler maps a global index back to (chunk, local offset) by each
   * chunk's edge-count range.
   */
  readonly nextGlobalEdgeIndex: number;
  /**
   * Store parent-slot index (as in `LayoutInput.resolvedParentSlots`) to the lane and global edge index waiting on that slot: a
   * direct lookup, never a scan, bounded by the open frontier, not row count.
   */
  readonly pendingBySlot: ReadonlyMap<number, PendingEdge>;
}

/** `openLanes[lane]` when the lane holds no commit and is free to be claimed. */
export const LANE_EMPTY = -1;
/**
 * `openLanes[lane]` when waiting on a parent not loaded yet; distinct from `LANE_EMPTY` because a pending lane cannot be
 * claimed by an unrelated new lane.
 */
export const LANE_PENDING = -2;

export interface PendingEdge {
  readonly lane: number;
  readonly globalEdgeIndex: number;
}

/** Colour-assignment state, carried in the frontier so a lane reused after closing does
 *  not inherit its old colour and two runs over the same topology stay byte-identical. */
export interface ColorState {
  readonly nextColor: number;
  readonly paletteSize: number;
}

export const DEFAULT_PALETTE_SIZE = 8;

// Worker message shapes (types only) — what layout.worker.ts will speak. Declared here,
// not invented separately by the IPC contract and the worker, so the two cannot drift.

export interface LayoutRequest {
  /** Monotonically increasing per repo; lets a superseded request's response be dropped by a
   *  caller that raced ahead (e.g. two Load more presses in quick succession). */
  readonly sequence: number;
  readonly input: LayoutInput;
  readonly frontier: LayoutFrontier | undefined;
}

export interface LayoutResponse {
  readonly sequence: number;
  readonly chunk: LayoutChunk;
  readonly frontier: LayoutFrontier;
}
