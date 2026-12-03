/**
 * The buffer layout is what the IPC contract and renderer must agree on, and is costly to change.
 */

/**
 * Row range `layoutInput()` hands to `layoutAppend()`, plus whole-store parent CSR columns
 * (absolute indices): earlier-chunk patches need parents outside the range.
 */
export interface LayoutInput {
  readonly from: number;
  readonly to: number;
  readonly parentOffsets: Uint32Array;
  readonly parentRows: Int32Array;
  /** From `appendPage()`'s `AppendResult`: slots that just became resolvable. */
  readonly resolvedParentSlots: Uint32Array;
}

/**
 * Edge field offsets in an `EDGE_STRIDE` slice of `LayoutChunk.edges`: one interleaved
 * `Uint32Array`, one transfer, adjacent words per scan.
 */
export const EDGE_STRIDE = 6;
export const EDGE_FROM_ROW = 0;
export const EDGE_TO_ROW = 1;
export const EDGE_FROM_LANE = 2;
export const EDGE_TO_LANE = 3;
export const EDGE_COLOR = 4;
/**
 * Lane on pass-through rows, set at append and never patched, so a converging branch-out edge keeps
 * its lane.
 */
export const EDGE_RUN_LANE = 5;

/**
 * Edge to a parent outside the loaded range or below a shallow boundary; the renderer runs it off
 * the bottom. `0xffffffff` keeps fields unsigned.
 */
export const UNRESOLVED_ROW = 0xffffffff;

/** Patch field offsets in a `PATCH_STRIDE` slice: `(globalEdgeIndex, toRow, toLane)`. */
export const PATCH_STRIDE = 3;
export const PATCH_EDGE_INDEX = 0;
export const PATCH_TO_ROW = 1;
export const PATCH_TO_LANE = 2;
/**
 * Slot a patch leaves alone; reuses `UNRESOLVED_ROW`'s bits, never a resolved value, so meanings
 * never collide.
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
   * CSR into `edges`: `edgeIndex[row - from]` is the first edge at `row`; length `(to - from) + 1`;
   * O(1) window lookup.
   */
  readonly edgeIndex: Uint32Array;
  /**
   * `(globalEdgeIndex, toRow, toLane)` records correcting earlier-chunk edges, so Load more skips
   * re-layout; `PATCH_UNCHANGED` marks an unpatched slot.
   */
  readonly patches: Uint32Array;
  /** High-water mark of lanes allocated, so a consumer sizes the graph column without scanning. */
  readonly laneCount: number;
  /**
   * Largest `toRow - fromRow`: how far above a window the renderer looks back for a pass-through
   * edge.
   */
  readonly maxEdgeSpan: number;
  /** Each `ArrayBuffer` backing this chunk's arrays once, for `postMessage` transfer. */
  readonly transfer: readonly ArrayBuffer[];
}

/**
 * Opaque outside `core/graph/*`: clone-safe state `layoutAppend()` resumes from at a page boundary;
 * returned, never module state, so repos never mix.
 */
export interface LayoutFrontier {
  readonly nextRow: number;
  /** High-water mark of lanes across all chunks, never smaller than an earlier chunk's. */
  readonly laneCount: number;
  /**
   * Row each lane waits for, or a sentinel; a closed lane's slot is reused by a later `LANE_EMPTY`
   * claim.
   */
  readonly openLanes: readonly number[];
  /** Colour of each open lane, parallel to `openLanes`. */
  readonly laneColors: readonly number[];
  /**
   * Global edge index that last set `openLanes[lane]` to a real row, parallel to `openLanes`; `-1`
   * if none. Convergence (`lanes.ts`) patches the edge through it.
   */
  readonly laneEdge: readonly number[];
  readonly colorState: ColorState;
  /** Next number in the global edge sequence, so a later patch can name an earlier chunk's edge. */
  readonly nextGlobalEdgeIndex: number;
  /**
   * Parent-slot index to the lane and edge waiting on it: direct lookup bounded by the open
   * frontier, not row count.
   */
  readonly pendingBySlot: ReadonlyMap<number, PendingEdge>;
}

/** `openLanes[lane]` for a free lane. */
export const LANE_EMPTY = -1;
/**
 * `openLanes[lane]` waiting on an unloaded parent; distinct from `LANE_EMPTY` so no unrelated lane
 * claims it.
 */
export const LANE_PENDING = -2;

export interface PendingEdge {
  readonly lane: number;
  readonly globalEdgeIndex: number;
}

/**
 * Colour state carried in the frontier, so a reused lane keeps no old colour and reruns stay
 * byte-identical.
 */
export interface ColorState {
  readonly nextColor: number;
  readonly paletteSize: number;
}

export const DEFAULT_PALETTE_SIZE = 8;

// Worker message shapes, declared here so the IPC contract and worker cannot drift.

export interface LayoutRequest {
  /** Increases per repo, so a caller that raced ahead can drop a superseded response. */
  readonly sequence: number;
  readonly input: LayoutInput;
  readonly frontier: LayoutFrontier | undefined;
}

export interface LayoutResponse {
  readonly sequence: number;
  readonly chunk: LayoutChunk;
  readonly frontier: LayoutFrontier;
}
