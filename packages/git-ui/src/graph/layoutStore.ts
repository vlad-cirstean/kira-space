/** Main-thread pure accumulator ("the reassembler"): owns every `LayoutChunk` and answers a row's lane/colour and the
 *  edge segments crossing its band. No Vue, DOM or SlickGrid. */
import {
  AssertionError,
  assert,
  EDGE_COLOR,
  EDGE_FROM_LANE,
  EDGE_FROM_ROW,
  EDGE_RUN_LANE,
  EDGE_STRIDE,
  EDGE_TO_LANE,
  EDGE_TO_ROW,
  type LayoutChunk,
  PATCH_EDGE_INDEX,
  PATCH_STRIDE,
  PATCH_TO_LANE,
  PATCH_TO_ROW,
  PATCH_UNCHANGED,
  UNRESOLVED_ROW,
} from '@kira/git-core';

export interface RowVisual {
  readonly lane: number;
  readonly color: number;
}

/** One edge's crossing of a row's band; `fromRow`/`toRow` are absolute (`toRow` may be `UNRESOLVED_ROW`), not
 *  relative to the queried row. */
export interface EdgeSegment {
  readonly fromRow: number;
  readonly toRow: number;
  readonly fromLane: number;
  /** The lane the edge occupies on its pass-through rows (`EDGE_RUN_LANE`). */
  readonly runLane: number;
  readonly toLane: number;
  readonly color: number;
}

/** Edges longer than this many rows, or unresolved, are indexed apart: resolved ones in `#longBlocks` per covered
 *  block, unresolved in `#openLongEdges`. */
const LONG_EDGE_ROWS = 64;

/** Reference into the owning chunk's `edges` buffer, not a copy: patches mutate it in place, so re-reads stay current. */
interface LongEdgeRef {
  readonly chunkIndex: number;
  readonly localIndex: number;
  readonly fromRow: number;
}

/** Orders `out[from, to)` by `fromRow`, stably — insertion sort: the slice is a row's few long
 *  edges, already almost in order. */
function sortByFromRow(out: EdgeSegment[], from: number, to: number): void {
  for (let i = from + 1; i < to; i++) {
    const item = out[i] as EdgeSegment;
    let j = i - 1;
    while (j >= from && (out[j] as EdgeSegment).fromRow > item.fromRow) {
      out[j + 1] = out[j] as EdgeSegment;
      j--;
    }
    out[j + 1] = item;
  }
}

function edgeCount(chunk: LayoutChunk): number {
  return chunk.edges.length / EDGE_STRIDE;
}

function readSegment(chunk: LayoutChunk, localIndex: number): EdgeSegment {
  const base = localIndex * EDGE_STRIDE;
  return {
    fromRow: chunk.edges[base + EDGE_FROM_ROW] as number,
    toRow: chunk.edges[base + EDGE_TO_ROW] as number,
    fromLane: chunk.edges[base + EDGE_FROM_LANE] as number,
    runLane: chunk.edges[base + EDGE_RUN_LANE] as number,
    toLane: chunk.edges[base + EDGE_TO_LANE] as number,
    color: chunk.edges[base + EDGE_COLOR] as number,
  };
}

/** Whether `segment` paints in `row`'s band: the lane's vertical run or the arc at either endpoint; inclusive of
 *  `fromRow` and `toRow`. */
function coversRow(segment: EdgeSegment, row: number): boolean {
  if (row < segment.fromRow) return false;
  return segment.toRow === UNRESOLVED_ROW || row <= segment.toRow;
}

/** Decides `#longEdges` membership at first append (unresolved is long). Not recomputable: a patch can shorten it,
 *  and re-deriving would double-report a segment. */
function isLongAtAppendTime(segment: EdgeSegment): boolean {
  return segment.toRow === UNRESOLVED_ROW || segment.toRow - segment.fromRow > LONG_EDGE_ROWS;
}

interface ChunkSlice {
  readonly chunk: LayoutChunk;
  readonly chunkIndex: number;
  readonly localFrom: number;
  readonly localToExclusive: number;
}

/** Accumulates `LayoutChunk`s without flattening (transferred, not copied). `segmentsInRow` runs two disjoint scans:
 *  a CSR window over the `LONG_EDGE_ROWS` rows above the row, and the row's long-edge block bucket plus unresolved
 *  edges. Neither walks history. */
export class LayoutStore {
  readonly #chunks: LayoutChunk[] = [];
  /** First global edge index of each chunk; parallel to `#chunks`, strictly increasing; patches resolve
   *  `globalEdgeIndex` against it. */
  readonly #chunkEdgeStart: number[] = [];
  #nextGlobalEdgeIndex = 0;
  /** Resolved long edges covering any row of block `b` (`LONG_EDGE_ROWS` rows each), so a row query reads one bucket. */
  readonly #longBlocks: Array<LongEdgeRef[] | undefined> = [];
  /** Long edges still `UNRESOLVED_ROW` cover every row down to the loaded end, so no bucket holds them;
   *  `#resolveLong` moves or drops them. */
  readonly #openLongEdges: LongEdgeRef[] = [];
  #longEdgeTotal = 0;
  /** Per chunk: local edge indices decided long at append time (frozen); the CSR scan excludes them so each edge is
   *  reported once. */
  readonly #longLocalIndices: Array<Set<number>> = [];
  #rowCount = 0;
  #laneCount = 0;

  get rowCount(): number {
    return this.#rowCount;
  }

  get laneCount(): number {
    return this.#laneCount;
  }

  /** Count of indexed long edges, exposed so tests can prove `#resolveLong`'s bound; no renderer reads it. */
  get longEdgeCount(): number {
    return this.#longEdgeTotal;
  }

  clear(): void {
    this.#chunks.length = 0;
    this.#chunkEdgeStart.length = 0;
    this.#nextGlobalEdgeIndex = 0;
    this.#longBlocks.length = 0;
    this.#openLongEdges.length = 0;
    this.#longEdgeTotal = 0;
    this.#longLocalIndices.length = 0;
    this.#rowCount = 0;
    this.#laneCount = 0;
  }

  append(chunk: LayoutChunk): void {
    assert(
      chunk.from === this.#rowCount,
      `LayoutStore.append: chunk [${chunk.from}, ${chunk.to}) does not continue the store's ` +
        `${this.#rowCount} loaded rows — chunks must be appended contiguously and in order`,
    );

    // Patches name edges in earlier chunks only (same-chunk targets are patched before packing), so this runs before
    // the new chunk is registered.
    this.#applyPatches(chunk);

    const chunkIndex = this.#chunks.length;
    this.#chunks.push(chunk);
    this.#chunkEdgeStart.push(this.#nextGlobalEdgeIndex);
    const count = edgeCount(chunk);
    this.#nextGlobalEdgeIndex += count;

    const longLocalIndices = new Set<number>();
    this.#longLocalIndices.push(longLocalIndices);
    for (let localIndex = 0; localIndex < count; localIndex++) {
      const segment = readSegment(chunk, localIndex);
      if (isLongAtAppendTime(segment)) {
        longLocalIndices.add(localIndex);
        const ref: LongEdgeRef = { chunkIndex, localIndex, fromRow: segment.fromRow };
        this.#longEdgeTotal++;
        if (segment.toRow === UNRESOLVED_ROW) this.#openLongEdges.push(ref);
        else this.#registerLong(ref, segment.toRow);
      }
    }

    this.#rowCount = chunk.to;
    this.#laneCount = Math.max(this.#laneCount, chunk.laneCount);
  }

  laneOf(row: number): number {
    const { chunk, localRow } = this.#locateRow(row);
    return chunk.laneOf[localRow] as number;
  }

  colorOf(row: number): number {
    const { chunk, localRow } = this.#locateRow(row);
    return chunk.colorOf[localRow] as number;
  }

  /** Every segment painting in this row's band; writes `out` by index and returns the count so a reused array never
   *  reallocates. */
  segmentsInRow(row: number, out: EdgeSegment[]): number {
    assert(
      row >= 0 && row < this.#rowCount,
      `LayoutStore.segmentsInRow(${row}): out of range [0, ${this.#rowCount})`,
    );
    let count = this.#collectShortSegments(row, out, 0);
    count = this.#collectLongSegments(row, out, count);
    return count;
  }

  /** Patches resolve a `toRow` or converge a `toLane` of an earlier chunk's dangling edge; each `PATCH_STRIDE` record
   *  holds `PATCH_UNCHANGED` in the field it leaves. Writes straight into the chunk's `edges` buffer. */
  #applyPatches(chunk: LayoutChunk): void {
    for (let i = 0; i < chunk.patches.length; i += PATCH_STRIDE) {
      const globalEdgeIndex = chunk.patches[i + PATCH_EDGE_INDEX] as number;
      const toRow = chunk.patches[i + PATCH_TO_ROW] as number;
      const toLane = chunk.patches[i + PATCH_TO_LANE] as number;
      const target = this.#findChunkForGlobalEdgeIndex(globalEdgeIndex);
      const owner = this.#chunks[target.chunkIndex] as LayoutChunk;
      const base = target.localIndex * EDGE_STRIDE;
      if (toRow !== PATCH_UNCHANGED) {
        owner.edges[base + EDGE_TO_ROW] = toRow;
        this.#resolveLong(target.chunkIndex, target.localIndex, toRow);
      }
      if (toLane !== PATCH_UNCHANGED) owner.edges[base + EDGE_TO_LANE] = toLane;
    }
  }

  /** Most `UNRESOLVED_ROW` edges resolve to a short span next chunk; called once per edge on a `toRow` patch: a long
   *  edge moves from `#openLongEdges` to `#longBlocks`, a short one leaves `#longLocalIndices` so the CSR window
   *  picks it up. */
  #resolveLong(chunkIndex: number, localIndex: number, toRow: number): void {
    const longLocalIndices = this.#longLocalIndices[chunkIndex] as Set<number>;
    if (!longLocalIndices.has(localIndex)) return; // wasn't long-at-append-time; nothing to do.
    const index = this.#openLongEdges.findIndex(
      (ref) => ref.chunkIndex === chunkIndex && ref.localIndex === localIndex,
    );
    assert(index !== -1, 'LayoutStore: unresolved long edge missing from #openLongEdges');
    const ref = this.#openLongEdges[index] as LongEdgeRef;
    this.#openLongEdges.splice(index, 1);
    if (toRow - ref.fromRow > LONG_EDGE_ROWS) {
      this.#registerLong(ref, toRow);
      return;
    }
    longLocalIndices.delete(localIndex);
    this.#longEdgeTotal--;
  }

  /** Files a resolved long edge into the bucket of every block its `[fromRow, toRow]` covers. */
  #registerLong(ref: LongEdgeRef, toRow: number): void {
    const lastBlock = Math.floor(toRow / LONG_EDGE_ROWS);
    for (let block = Math.floor(ref.fromRow / LONG_EDGE_ROWS); block <= lastBlock; block++) {
      const bucket = this.#longBlocks[block];
      if (bucket === undefined) this.#longBlocks[block] = [ref];
      else bucket.push(ref);
    }
  }

  /** Binary search over `#chunkEdgeStart`: the chunk whose own range contains `globalEdgeIndex`. */
  #findChunkForGlobalEdgeIndex(globalEdgeIndex: number): {
    chunkIndex: number;
    localIndex: number;
  } {
    let low = 0;
    let high = this.#chunkEdgeStart.length - 1;
    let found = -1;
    while (low <= high) {
      const mid = (low + high) >> 1;
      const start = this.#chunkEdgeStart[mid] as number;
      if (start <= globalEdgeIndex) {
        found = mid;
        low = mid + 1;
      } else {
        high = mid - 1;
      }
    }
    if (found === -1) {
      throw new AssertionError(
        `LayoutStore: patch names global edge ${globalEdgeIndex}, which no appended chunk owns`,
      );
    }
    return {
      chunkIndex: found,
      localIndex: globalEdgeIndex - (this.#chunkEdgeStart[found] as number),
    };
  }

  /** Binary search over `#chunks` by row range. */
  #locateRow(row: number): { chunk: LayoutChunk; localRow: number } {
    assert(
      row >= 0 && row < this.#rowCount,
      `LayoutStore: row ${row} out of range [0, ${this.#rowCount})`,
    );
    const chunk = this.#chunks[this.#chunkIndexAt(row)] as LayoutChunk;
    return { chunk, localRow: row - chunk.from };
  }

  /** Every chunk slice overlapping `[fromRow, toRowInclusive]`, clipped to each chunk's own
   *  range — a lookback window can span a chunk boundary, so this may yield more than one. */
  *#chunkSlices(fromRow: number, toRowInclusive: number): Generator<ChunkSlice> {
    if (this.#chunks.length === 0) return;
    let chunkIndex = this.#chunkIndexAt(Math.max(0, fromRow));
    while (chunkIndex < this.#chunks.length) {
      const chunk = this.#chunks[chunkIndex] as LayoutChunk;
      if (chunk.from > toRowInclusive) break;
      const localFrom = Math.max(fromRow, chunk.from) - chunk.from;
      const localToExclusive = Math.min(toRowInclusive, chunk.to - 1) - chunk.from + 1;
      yield { chunk, chunkIndex, localFrom, localToExclusive };
      chunkIndex++;
    }
  }

  #chunkIndexAt(row: number): number {
    let low = 0;
    let high = this.#chunks.length - 1;
    while (low <= high) {
      const mid = (low + high) >> 1;
      const chunk = this.#chunks[mid] as LayoutChunk;
      if (row < chunk.from) high = mid - 1;
      else if (row >= chunk.to) low = mid + 1;
      else return mid;
    }
    throw new AssertionError(`LayoutStore: row ${row} not covered by any appended chunk`);
  }

  /** The CSR window scan: every short edge starting in `[row - LONG_EDGE_ROWS, row]` that covers `row`.
   *  A short edge starting further back cannot still be open, so the window is exact. */
  #collectShortSegments(row: number, out: EdgeSegment[], countIn: number): number {
    let count = countIn;
    const windowStart = Math.max(0, row - LONG_EDGE_ROWS);
    for (const { chunk, chunkIndex, localFrom, localToExclusive } of this.#chunkSlices(
      windowStart,
      row,
    )) {
      const longLocalIndices = this.#longLocalIndices[chunkIndex] as Set<number>;
      const edgeStart = chunk.edgeIndex[localFrom] as number;
      const edgeEnd = chunk.edgeIndex[localToExclusive] as number;
      for (let localIndex = edgeStart; localIndex < edgeEnd; localIndex++) {
        if (longLocalIndices.has(localIndex)) continue; // handled exclusively by #collectLongSegments
        const segment = readSegment(chunk, localIndex);
        if (coversRow(segment, row)) {
          out[count] = segment;
          count++;
        }
      }
    }
    return count;
  }

  /** Long-edge scan: the row's `#longBlocks` bucket plus unresolved edges, ordered by `fromRow` as the painter
   *  expects. */
  #collectLongSegments(row: number, out: EdgeSegment[], countIn: number): number {
    let count = countIn;
    const bucket = this.#longBlocks[Math.floor(row / LONG_EDGE_ROWS)];
    if (bucket !== undefined) {
      for (const ref of bucket) {
        if (ref.fromRow > row) continue;
        const chunk = this.#chunks[ref.chunkIndex] as LayoutChunk;
        const toRow = chunk.edges[ref.localIndex * EDGE_STRIDE + EDGE_TO_ROW] as number;
        if (row > toRow) continue;
        out[count] = readSegment(chunk, ref.localIndex);
        count++;
      }
    }
    for (const ref of this.#openLongEdges) {
      if (ref.fromRow > row) continue;
      out[count] = readSegment(this.#chunks[ref.chunkIndex] as LayoutChunk, ref.localIndex);
      count++;
    }
    sortByFromRow(out, countIn, count);
    return count;
  }
}
