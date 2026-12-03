import { assert } from '../lib/assert.ts';
import { growUint32 } from '../lib/typed.ts';
import {
  EDGE_COLOR,
  EDGE_FROM_LANE,
  EDGE_FROM_ROW,
  EDGE_RUN_LANE,
  EDGE_STRIDE,
  EDGE_TO_LANE,
  EDGE_TO_ROW,
  PATCH_UNCHANGED,
  UNRESOLVED_ROW,
} from './types.ts';

export interface BuiltEdges {
  /** `EDGE_STRIDE`-wide records, sorted by `fromRow`, trimmed to exactly the appended count. */
  readonly edges: Uint32Array;
  /** CSR into `edges`: length `rowCount + 1`, indexed by `row - from`. */
  readonly edgeIndex: Uint32Array;
  /**
   * `PATCH_STRIDE`-wide `(globalEdgeIndex, toRow, toLane)` records patching an earlier chunk's
   * edge; see `LayoutChunk.patches` for the `PATCH_UNCHANGED` sentinel.
   */
  readonly patches: Uint32Array;
  readonly maxEdgeSpan: number;
}

/**
 * One chunk's edges. `startGlobalIndex` continues the cross-chunk numbering `patchTarget` needs
 * (see `LayoutFrontier.nextGlobalEdgeIndex`).
 */
export class EdgeBuffer {
  #edges = new Uint32Array(0) as Uint32Array<ArrayBuffer>;
  #count = 0;
  // flat PATCH_STRIDE-wide groups: [globalEdgeIndex, toRow, toLane, globalEdgeIndex, …]
  #patches: number[] = [];
  #maxEdgeSpan = 0;
  #lastFromRow = -1;
  readonly #startGlobalIndex: number;

  constructor(startGlobalIndex: number) {
    this.#startGlobalIndex = startGlobalIndex;
  }

  /**
   * Appends one edge; `fromRow` must be >= every earlier `fromRow` in this chunk (the `edgeIndex`
   * sort invariant). Asserted, since an out-of-order emit would corrupt every window query.
   */
  append(fromRow: number, toRow: number, fromLane: number, toLane: number, color: number): number {
    assert(
      fromRow >= this.#lastFromRow,
      `EdgeBuffer.append: fromRow ${fromRow} precedes the last-appended ${this.#lastFromRow} — ` +
        `edges must be emitted in non-decreasing fromRow order`,
    );
    this.#lastFromRow = fromRow;

    const localIndex = this.#count;
    const requiredLength = (localIndex + 1) * EDGE_STRIDE;
    if (requiredLength > this.#edges.length) this.#edges = growUint32(this.#edges, requiredLength);
    const base = localIndex * EDGE_STRIDE;
    this.#edges[base + EDGE_FROM_ROW] = fromRow;
    this.#edges[base + EDGE_TO_ROW] = toRow;
    this.#edges[base + EDGE_FROM_LANE] = fromLane;
    this.#edges[base + EDGE_TO_LANE] = toLane;
    this.#edges[base + EDGE_COLOR] = color;
    this.#edges[base + EDGE_RUN_LANE] = toLane;
    this.#count++;

    if (toRow !== UNRESOLVED_ROW) {
      const span = toRow - fromRow;
      if (span > this.#maxEdgeSpan) this.#maxEdgeSpan = span;
    }
    return this.#startGlobalIndex + localIndex;
  }

  /**
   * Sets a previously `UNRESOLVED_ROW` target once the parent resolves: in place if
   * `globalEdgeIndex` is in this buffer, else as a `(globalEdgeIndex, toRow, PATCH_UNCHANGED)`
   * record in `#patches`, which is how Load more fixes an earlier page without re-laying it out.
   */
  patchTarget(globalEdgeIndex: number, toRow: number): void {
    if (globalEdgeIndex >= this.#startGlobalIndex) {
      const localIndex = globalEdgeIndex - this.#startGlobalIndex;
      assert(
        localIndex < this.#count,
        `EdgeBuffer.patchTarget(${globalEdgeIndex}): not yet appended in this chunk`,
      );
      const base = localIndex * EDGE_STRIDE;
      const fromRow = this.#edges[base + EDGE_FROM_ROW] as number;
      this.#edges[base + EDGE_TO_ROW] = toRow;
      const span = toRow - fromRow;
      if (span > this.#maxEdgeSpan) this.#maxEdgeSpan = span;
      return;
    }
    this.#patches.push(globalEdgeIndex, toRow, PATCH_UNCHANGED);
  }

  /**
   * The counterpart of `patchTarget`: a lane found at its target row's processing (`lanes.ts` step
   * 2) to converge into `toLane`. Sets `EDGE_TO_LANE` (`EDGE_RUN_LANE` stays, keeping a branch-out
   * edge in its lane until its last row), in place or as a cross-chunk `(globalEdgeIndex,
   * PATCH_UNCHANGED, toLane)` record. A `toRow` resolution and a `toLane` convergence for one edge
   * stay two independent records.
   */
  patchConvergence(globalEdgeIndex: number, toLane: number): void {
    if (globalEdgeIndex >= this.#startGlobalIndex) {
      const localIndex = globalEdgeIndex - this.#startGlobalIndex;
      assert(
        localIndex < this.#count,
        `EdgeBuffer.patchConvergence(${globalEdgeIndex}): not yet appended in this chunk`,
      );
      const base = localIndex * EDGE_STRIDE;
      this.#edges[base + EDGE_TO_LANE] = toLane;
      return;
    }
    this.#patches.push(globalEdgeIndex, PATCH_UNCHANGED, toLane);
  }

  get count(): number {
    return this.#count;
  }

  get nextGlobalIndex(): number {
    return this.#startGlobalIndex + this.#count;
  }

  get maxEdgeSpan(): number {
    return this.#maxEdgeSpan;
  }

  /**
   * Builds the CSR index and trims every buffer to its appended length. `edgeIndex` is sized `(to -
   * from) + 1` whether or not every row has an edge.
   */
  build(from: number, to: number): BuiltEdges {
    const rowCount = to - from;
    const edgeIndex = new Uint32Array(rowCount + 1);
    // A single sweep suffices because of the sort invariant: edges are grouped by fromRow in
    // non-decreasing order, so edgeIndex[r+1] is simply "how many edges have fromRow <= r".
    let edgeCursor = 0;
    for (let row = from; row < to; row++) {
      while (
        edgeCursor < this.#count &&
        (this.#edges[edgeCursor * EDGE_STRIDE + EDGE_FROM_ROW] as number) === row
      ) {
        edgeCursor++;
      }
      edgeIndex[row - from + 1] = edgeCursor;
    }
    return {
      edges: this.#edges.subarray(0, this.#count * EDGE_STRIDE),
      edgeIndex,
      patches: Uint32Array.from(this.#patches),
      maxEdgeSpan: this.#maxEdgeSpan,
    };
  }
}
