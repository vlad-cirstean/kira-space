import { describe, expect, test } from 'bun:test';
import {
  EDGE_STRIDE,
  type LayoutChunk,
  PATCH_STRIDE,
  PATCH_UNCHANGED,
  UNRESOLVED_ROW,
} from '@kira/git-core';
import { type EdgeSegment, LayoutStore } from './layoutStore.ts';

/** Hand-built `LayoutChunk`. `edges` are `[fromRow, toRow, fromLane, toLane, color]` tuples
 * sorted by fromRow, all starting at `from`. */
function buildChunk(
  from: number,
  to: number,
  edges: ReadonlyArray<readonly [number, number, number, number, number]>,
  laneCount = 2,
): LayoutChunk {
  const rowCount = to - from;
  const edgeData = new Uint32Array(edges.length * EDGE_STRIDE);
  for (const [i, edge] of edges.entries()) {
    edgeData.set([...edge, edge[3]], i * EDGE_STRIDE); // run lane = target lane
  }
  const edgeIndex = new Uint32Array(rowCount + 1);
  for (let r = 1; r <= rowCount; r++) edgeIndex[r] = edges.length; // every edge starts at row `from`.
  return {
    from,
    to,
    laneOf: new Uint32Array(rowCount),
    colorOf: new Uint32Array(rowCount),
    edges: edgeData,
    edgeIndex,
    patches: new Uint32Array(0),
    laneCount,
    maxEdgeSpan: 0,
    transfer: [],
  };
}

function buildPatchChunk(
  from: number,
  to: number,
  patches: ReadonlyArray<readonly [number, number, number]>,
): LayoutChunk {
  const rowCount = to - from;
  const patchData = new Uint32Array(patches.length * PATCH_STRIDE);
  for (const [i, patch] of patches.entries()) {
    patchData.set(patch, i * PATCH_STRIDE);
  }
  return {
    from,
    to,
    laneOf: new Uint32Array(rowCount),
    colorOf: new Uint32Array(rowCount),
    edges: new Uint32Array(0),
    edgeIndex: new Uint32Array(rowCount + 1),
    patches: patchData,
    laneCount: 2,
    maxEdgeSpan: 0,
    transfer: [],
  };
}

// `segmentsInRow` must equal `coversRow` for a since-closed long edge and a still-open one:
// `#collectLongSegments` skips an edge patched short, without allocating.
describe('LayoutStore — long-edge segment collection stays correct after a patch closes one early', () => {
  test('a long edge closed by a later patch is excluded past its own toRow, but still included at/before it', () => {
    const store = new LayoutStore();

    // Chunk 0: two unresolved edges, both classified long and added to #longEdges.
    const chunk0 = buildChunk(0, 3, [
      // edge0: patched to toRow=1 by chunk1, closing almost at once.
      [0, UNRESOLVED_ROW, 0, 0, 1],
      // edge1: never patched; open for the store's life.
      [0, UNRESOLVED_ROW, 1, 1, 2],
    ]);
    store.append(chunk0);

    // Chunk 1 patches edge0 (global index 0) to toRow=1 before it is registered.
    const chunk1 = buildPatchChunk(3, 12, [[0, 1, PATCH_UNCHANGED]]);
    store.append(chunk1);

    expect(store.rowCount).toBe(12);

    const out: EdgeSegment[] = [];

    // Row 11: only edge1 (still open) renders; edge0 must be excluded.
    const countAt11 = store.segmentsInRow(11, out);
    expect(countAt11).toBe(1);
    expect(out[0]?.color).toBe(2); // edge0 (color 1) must be absent
    expect(out[0]?.toRow).toBe(UNRESOLVED_ROW);

    // Row 1: edge0's toRow is inclusive, so both edges render.
    const out2: typeof out = [];
    const countAt1 = store.segmentsInRow(1, out2);
    expect(countAt1).toBe(2);
    const colorsAt1 = out2
      .slice(0, 2)
      .map((s) => s.color)
      .sort((a, b) => a - b);
    expect(colorsAt1).toEqual([1, 2]);

    // Row 2: edge0 must already be excluded, proving the boundary.
    const out3: typeof out = [];
    const countAt2 = store.segmentsInRow(2, out3);
    expect(countAt2).toBe(1);
    expect(out3[0]?.color).toBe(2);
  });

  test('a long edge that never resolves stays included at every row through the end of history', () => {
    const store = new LayoutStore();
    const chunk0 = buildChunk(0, 3, [[0, UNRESOLVED_ROW, 0, 0, 7]]);
    store.append(chunk0);
    const chunk1 = buildChunk(3, 20, []); // no patches: the edge above never resolves
    store.append(chunk1);

    for (const row of [0, 2, 3, 10, 19]) {
      const out: EdgeSegment[] = [];
      const count = store.segmentsInRow(row, out);
      expect(count).toBe(1);
      expect(out[0]?.color).toBe(7);
    }
  });
});

// #longEdges is scanned per rendered row, so it must stay bounded by genuinely long or unresolved
// edges, not chunks loaded.
describe('LayoutStore — #longEdges does not grow without bound as pending edges resolve short', () => {
  test('an edge that resolves short in the very next chunk is demoted out of #longEdges', () => {
    const store = new LayoutStore();
    const chunk0 = buildChunk(0, 1, [[0, UNRESOLVED_ROW, 0, 0, 1]]);
    store.append(chunk0);
    expect(store.longEdgeCount).toBe(1); // unresolved at append time — long, as designed.

    // Resolves edge0 to toRow=1, a span of 1.
    const chunk1 = buildPatchChunk(1, 2, [[0, 1, PATCH_UNCHANGED]]);
    store.append(chunk1);
    expect(store.longEdgeCount).toBe(0); // demoted

    // Still reported, now via the CSR window.
    const out: EdgeSegment[] = [];
    expect(store.segmentsInRow(1, out)).toBe(1);
    expect(out[0]?.color).toBe(1);
  });

  test('loading many chunks whose pending edges each resolve short keeps #longEdges near zero, not O(chunks)', () => {
    const store = new LayoutStore();
    const chunkCount = 200;
    // Chunk c opens one unresolved edge and patches the previous to toRow=c; all but the last
    // demote.
    for (let c = 0; c < chunkCount; c++) {
      const patches: Array<[number, number, number]> = c > 0 ? [[c - 1, c, PATCH_UNCHANGED]] : [];
      const chunk: LayoutChunk = {
        ...buildChunk(c, c + 1, [[c, UNRESOLVED_ROW, 0, 0, c]]),
        patches: new Uint32Array(patches.flat()),
      };
      store.append(chunk);
    }
    // Only the last chunk's unresolved entry remains; pre-fix this was 200.
    expect(store.longEdgeCount).toBe(1);
  });
});
