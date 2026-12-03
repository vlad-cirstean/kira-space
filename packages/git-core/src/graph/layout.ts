/**
 * Worker transfers must be transfers, and a transfer detaches its source; re-laying out from row 0
 * every page would re-copy the whole parent structure into the worker each time.
 */
import { assignLanes } from './lanes.ts';
import type { LayoutChunk, LayoutFrontier, LayoutInput } from './types.ts';

export interface LayoutAppendResult {
  readonly chunk: LayoutChunk;
  readonly frontier: LayoutFrontier;
}

export function layoutAppend(input: LayoutInput, frontier?: LayoutFrontier): LayoutAppendResult {
  const {
    laneOf,
    colorOf,
    edgeBuffer,
    laneCount,
    frontier: newFrontier,
  } = assignLanes(input, frontier);
  const built = edgeBuffer.build(input.from, input.to);
  const transfer = [
    ...new Set<ArrayBuffer>([
      laneOf.buffer as ArrayBuffer,
      colorOf.buffer as ArrayBuffer,
      built.edges.buffer as ArrayBuffer,
      built.edgeIndex.buffer as ArrayBuffer,
      built.patches.buffer as ArrayBuffer,
    ]),
  ];

  const chunk: LayoutChunk = {
    from: input.from,
    to: input.to,
    laneOf,
    colorOf,
    edges: built.edges,
    edgeIndex: built.edgeIndex,
    patches: built.patches,
    laneCount,
    maxEdgeSpan: built.maxEdgeSpan,
    transfer,
  };

  return { chunk, frontier: newFrontier };
}

/**
 * Every distinct `ArrayBuffer` backing `chunk`'s typed arrays, once: what `postMessage(chunk, {
 * transfer })` takes. A buffer listed twice throws; one omitted is silently cloned, which shows up
 * as an unexplained memory regression. Every array is allocated locally as a plain `ArrayBuffer`,
 * never a `SharedArrayBuffer` (which TypeScript's generics leave possible), so the cast is a fact
 * about construction, not a type-checker bypass.
 */
export function layoutTransferList(chunk: LayoutChunk): ArrayBuffer[] {
  const buffers = new Set<ArrayBuffer>([
    chunk.laneOf.buffer as ArrayBuffer,
    chunk.colorOf.buffer as ArrayBuffer,
    chunk.edges.buffer as ArrayBuffer,
    chunk.edgeIndex.buffer as ArrayBuffer,
    chunk.patches.buffer as ArrayBuffer,
  ]);
  return [...buffers];
}
