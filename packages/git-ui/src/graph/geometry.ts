/** Pixel geometry of the graph column. Below both consumers because `columns.ts`'s width formula
 * needs it; `rowSvg.ts` re-exports `GEOMETRY`. */
export const GEOMETRY = {
  laneWidth: 13,
  padLeft: 11,
  gutterPad: 6,
  nodeRadius: 3.4,
  mergeRadius: 4.2,
  /** `5.6` clears the merge ring by a full `strokeWidth` and the ordinary dot by half, so a
   * merge-at-HEAD keeps both rings. */
  headRingRadius: 5.6,
  /** Outer edge 6.6 bleeds ~0.1px past the lane half-width (6.5): accepted, the 13px lane leaves
   * no room to thicken and clear the merge ring. */
  headRingStrokeWidth: 2.0,
  /** Soft disc behind the checked-out node, painted under the row's edges; a halo may reach
   * closer to the lane edge than a stroke. */
  headHaloRadius: 6.2,
  strokeWidth: 1.6,
  maxLanes: 12,
  overdraw: 0.5,
  /** All three dots plus gaps fit the compact row height and are smaller than `nodeRadius`, so a
   * placeholder never reads as a commit. */
  collapsedDotRadius: 1.8,
  collapsedDotGap: 4.5,
} as const;

/** Shared so `CommitGrid.vue`'s `setColumns` and the row-drawing gutter math cannot disagree. */
export function graphColumnWidth(laneCount: number): number {
  return (
    GEOMETRY.padLeft +
    Math.min(laneCount, GEOMETRY.maxLanes) * GEOMETRY.laneWidth +
    GEOMETRY.gutterPad
  );
}

/** Six lanes, not `maxLanes`' twelve: only the seed; a user drag may go past it, up to
 * `MAX_COLUMN_WIDTH`. */
export const DEFAULT_GRAPH_LANE_CAP = 6;
