/** Exports only the lane's class, never a colour: `--color-graph-lane-N` in `theme/git.css` reaches
 * SVG via utilities, so themes need no JavaScript. */
import { DEFAULT_PALETTE_SIZE } from '@kira/git-core';

// Every entry is a full literal: Tailwind emits only scanned strings.
const LANE_CLASS = [
  'stroke-graph-lane-0 fill-graph-lane-0',
  'stroke-graph-lane-1 fill-graph-lane-1',
  'stroke-graph-lane-2 fill-graph-lane-2',
  'stroke-graph-lane-3 fill-graph-lane-3',
  'stroke-graph-lane-4 fill-graph-lane-4',
  'stroke-graph-lane-5 fill-graph-lane-5',
  'stroke-graph-lane-6 fill-graph-lane-6',
  'stroke-graph-lane-7 fill-graph-lane-7',
] as const;

// Stroke-only twin of LANE_CLASS: lines and hollow rings, where `fill-none` must win the cascade.
const LANE_STROKE_CLASS = [
  'stroke-graph-lane-0',
  'stroke-graph-lane-1',
  'stroke-graph-lane-2',
  'stroke-graph-lane-3',
  'stroke-graph-lane-4',
  'stroke-graph-lane-5',
  'stroke-graph-lane-6',
  'stroke-graph-lane-7',
] as const;

/** Wraps modulo the palette size: a colour index past the palette reuses an earlier lane. */
export function laneClass(colorIndex: number, paletteSize: number = DEFAULT_PALETTE_SIZE): string {
  return LANE_CLASS[colorIndex % paletteSize] ?? '';
}

/** Same wrap as `laneClass`, stroke colour only. */
export function laneStrokeClass(
  colorIndex: number,
  paletteSize: number = DEFAULT_PALETTE_SIZE,
): string {
  return LANE_STROKE_CLASS[colorIndex % paletteSize] ?? '';
}

/** Shapes `rowSvg.ts` draws: commit, merge (several parents), stash, collapsed (branch-group
 * placeholder set by `readSlice`, never `nodeKindFor`). */
export type NodeKind = 'commit' | 'merge' | 'stash' | 'collapsed';

/** Stash wins over merge: a stash commit has two parents, and a merge shape would disagree with its
 * badge and italic subject. */
export function nodeKindFor(parentCount: number, isStash: boolean): NodeKind {
  if (isStash) return 'stash';
  return parentCount > 1 ? 'merge' : 'commit';
}
