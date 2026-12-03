/**
 * Children-before-parents order makes this valid: a commit's parents always have a strictly larger
 * row index than the commit, so the pass never looks behind itself. The patch rewrites `toLane`
 * only.
 */
import { assert } from '../lib/assert.ts';
import { advanceColorState, allocateColor, initialColorState } from './colors.ts';
import { EdgeBuffer } from './edges.ts';
import {
  LANE_EMPTY,
  LANE_PENDING,
  type LayoutFrontier,
  type LayoutInput,
  type PendingEdge,
  UNRESOLVED_ROW,
} from './types.ts';

/** `laneEdge`'s own "no edge" sentinel — a lane that is `LANE_EMPTY`/`LANE_PENDING`, or one that
 *  has simply never been claimed, holds this rather than a stale global edge index. */
const NO_EDGE = -1;

export interface LaneAssignment {
  readonly laneOf: Uint32Array;
  readonly colorOf: Uint32Array;
  readonly edgeBuffer: EdgeBuffer;
  readonly laneCount: number;
  readonly frontier: LayoutFrontier;
}

function freshFrontier(): LayoutFrontier {
  return {
    nextRow: 0,
    laneCount: 0,
    openLanes: [],
    laneColors: [],
    laneEdge: [],
    colorState: initialColorState(),
    nextGlobalEdgeIndex: 0,
    pendingBySlot: new Map(),
  };
}

/** Mutable working copy of a `LayoutFrontier` — the frontier type itself is immutable/plain
 *  for structured-clone safety; this pass mutates local arrays/maps and only freezes
 *  them back into a new `LayoutFrontier` once it returns. */
interface MutableState {
  openLanes: number[];
  laneColors: number[];
  laneEdge: number[];
  colorState: { nextColor: number; paletteSize: number };
  laneCount: number;
  pendingBySlot: Map<number, PendingEdge>;
}

function toMutable(frontier: LayoutFrontier | undefined): MutableState {
  const source = frontier ?? freshFrontier();
  return {
    openLanes: [...source.openLanes],
    laneColors: [...source.laneColors],
    laneEdge: [...source.laneEdge],
    colorState: { ...source.colorState },
    laneCount: source.laneCount,
    pendingBySlot: new Map(source.pendingBySlot),
  };
}

function neighbourColorsOf(state: MutableState, lane: number): number[] {
  const colors: number[] = [];
  if (lane > 0 && state.openLanes[lane - 1] !== LANE_EMPTY) {
    colors.push(state.laneColors[lane - 1] as number);
  }
  if (lane + 1 < state.laneCount && state.openLanes[lane + 1] !== LANE_EMPTY) {
    colors.push(state.laneColors[lane + 1] as number);
  }
  return colors;
}

/** Finds the leftmost lane in `[0, laneCount)` whose `openLanes` value equals `row`, skipping
 *  `skip` if given. -1 if none. */
function findExpectingLane(state: MutableState, row: number, skip: number | undefined): number {
  for (let lane = 0; lane < state.laneCount; lane++) {
    if (lane === skip) continue;
    if (state.openLanes[lane] === row) return lane;
  }
  return -1;
}

/** Allocates a lane for a new claim: the leftmost `LANE_EMPTY` slot, or a fresh one at the
 *  right edge if none is free — "route remaining parents into free or newly-allocated lanes". */
function allocateLane(state: MutableState): number {
  for (let lane = 0; lane < state.laneCount; lane++) {
    if (state.openLanes[lane] === LANE_EMPTY) return lane;
  }
  const lane = state.laneCount;
  state.laneCount++;
  state.openLanes.push(LANE_EMPTY);
  state.laneColors.push(0);
  state.laneEdge.push(NO_EDGE);
  return lane;
}

function assignColor(state: MutableState, lane: number): number {
  const color = allocateColor(state.colorState, neighbourColorsOf(state, lane));
  state.colorState = advanceColorState(state.colorState, color);
  state.laneColors[lane] = color;
  return color;
}

/** The forward pass over `input.from .. input.to`. */
export function assignLanes(
  input: LayoutInput,
  frontier: LayoutFrontier | undefined,
): LaneAssignment {
  const state = toMutable(frontier);
  const rowCount = input.to - input.from;
  const laneOf = new Uint32Array(rowCount);
  const colorOf = new Uint32Array(rowCount);
  const edgeBuffer = new EdgeBuffer(frontier?.nextGlobalEdgeIndex ?? 0);

  for (const slot of input.resolvedParentSlots) {
    const pending = state.pendingBySlot.get(slot);
    if (!pending) continue; // resolved by a lineage this frontier doesn't descend from
    const resolvedRow = input.parentRows[slot] as number;
    assert(resolvedRow >= 0, `assignLanes: resolvedParentSlots names slot ${slot} still -1`);
    edgeBuffer.patchTarget(pending.globalEdgeIndex, resolvedRow);
    state.openLanes[pending.lane] = resolvedRow;
    state.laneEdge[pending.lane] = pending.globalEdgeIndex;
    state.pendingBySlot.delete(slot);
  }

  for (let row = input.from; row < input.to; row++) {
    const localRow = row - input.from;

    // Step 1: claim the leftmost lane already expecting this row, or allocate one.
    let claimedLane = findExpectingLane(state, row, undefined);
    if (claimedLane === -1) {
      claimedLane = allocateLane(state);
      assignColor(state, claimedLane);
    }
    laneOf[localRow] = claimedLane;
    colorOf[localRow] = state.laneColors[claimedLane] as number;

    // Then free the lane.
    for (let lane = 0; lane < state.laneCount; lane++) {
      if (lane === claimedLane || state.openLanes[lane] !== row) continue;
      const edgeIndex = state.laneEdge[lane];
      if (edgeIndex !== NO_EDGE) edgeBuffer.patchConvergence(edgeIndex, claimedLane);
      state.openLanes[lane] = LANE_EMPTY;
      state.laneEdge[lane] = NO_EDGE;
    }

    const parentStart = input.parentOffsets[row] as number;
    const parentEnd = input.parentOffsets[row + 1] as number;
    const parentCount = parentEnd - parentStart;

    if (parentCount === 0) {
      state.openLanes[claimedLane] = LANE_EMPTY;
      state.laneEdge[claimedLane] = NO_EDGE;
      continue;
    }

    // Convergence is left to steps 1-2 above, which fire at the shared target row's processing and
    // so depend only on row order, identical between paged and one-pass by construction.
    const parent0Row = input.parentRows[parentStart] as number;
    if (parent0Row === -1) {
      state.openLanes[claimedLane] = LANE_PENDING;
      const edgeIndex = edgeBuffer.append(
        row,
        UNRESOLVED_ROW,
        claimedLane,
        claimedLane,
        state.laneColors[claimedLane] as number,
      );
      state.pendingBySlot.set(parentStart, { lane: claimedLane, globalEdgeIndex: edgeIndex });
    } else {
      state.openLanes[claimedLane] = parent0Row;
      const edgeIndex = edgeBuffer.append(
        row,
        parent0Row,
        claimedLane,
        claimedLane,
        state.laneColors[claimedLane] as number,
      );
      state.laneEdge[claimedLane] = edgeIndex;
    }

    for (let i = 1; i < parentCount; i++) {
      const slot = parentStart + i;
      const parentRow = input.parentRows[slot] as number;
      const newLane = allocateLane(state);
      const color = assignColor(state, newLane);
      if (parentRow === -1) {
        state.openLanes[newLane] = LANE_PENDING;
        const edgeIndex = edgeBuffer.append(row, UNRESOLVED_ROW, claimedLane, newLane, color);
        state.pendingBySlot.set(slot, { lane: newLane, globalEdgeIndex: edgeIndex });
      } else {
        state.openLanes[newLane] = parentRow;
        const edgeIndex = edgeBuffer.append(row, parentRow, claimedLane, newLane, color);
        state.laneEdge[newLane] = edgeIndex;
      }
    }
  }

  const newFrontier: LayoutFrontier = {
    nextRow: input.to,
    laneCount: state.laneCount,
    openLanes: state.openLanes,
    laneColors: state.laneColors,
    laneEdge: state.laneEdge,
    colorState: state.colorState,
    nextGlobalEdgeIndex: edgeBuffer.nextGlobalIndex,
    pendingBySlot: state.pendingBySlot,
  };

  return { laneOf, colorOf, edgeBuffer, laneCount: state.laneCount, frontier: newFrontier };
}
