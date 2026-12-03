/**
 * The graph column's pixel geometry: the mockup's numbers (`ROW_H 22`, `LANE_W 13`, `PAD_L 11`, node
 * radii, 1.6 px stroke). Below both consumers because `columns.ts`'s graph-column width formula
 * needs them too; `rowSvg.ts` re-exports `GEOMETRY` so there is one definition.
 */
export const GEOMETRY = {
  laneWidth: 13,
  padLeft: 11,
  gutterPad: 6,
  nodeRadius: 3.4,
  mergeRadius: 4.2,
  /** The HEAD ring radius. `5.6` clears the merge ring by a full `strokeWidth` and the ordinary dot
   *  (`nodeRadius` 3.4) by `strokeWidth / 2`, so a merge-at-HEAD's HEAD ring does not erase the
   *  merge ring. Outer edge `5.6 + 0.8` = `6.4` <= half the 13px lane (6.5). */
  headRingRadius: 5.6,
  /** The HEAD ring stroke, thicker than `strokeWidth` so the checked-out commit's ring reads
   *  heavier. Outer edge `5.6 + 1.0` = `6.6`, ~0.1px past the lane half-width (6.5): negligible
   *  bleed, accepted over shrinking the radius (the 13px lane leaves no room to thicken the stroke
   *  and keep the inner edge clear of the merge ring at 5.0). */
  headRingStrokeWidth: 2.0,
  /** A soft, low-opacity disc behind the checked-out node (painted under the row's edges in
   *  `rowSvg.ts`'s `buildRowSvg`); a halo may reach closer to the lane edge than a stroke. */
  headHaloRadius: 6.2,
  strokeWidth: 1.6,
  maxLanes: 12,
  overdraw: 0.5,
  /** The collapsed node's three stacked dots: all three plus gaps fit the compact row height
   *  (`columns.ts` `rowMetadata`), and are smaller than `nodeRadius` so a placeholder never reads
   *  as a commit. */
  collapsedDotRadius: 1.8,
  collapsedDotGap: 4.5,
} as const;

/**
 * The graph column's pixel width for a lane count (`padLeft + min(laneCount, MAX_LANES) × laneWidth
 * + gutterPad`). Shared so `CommitGrid.vue`'s `setColumns` recompute and the row-drawing gutter math
 * cannot disagree.
 */
export function graphColumnWidth(laneCount: number): number {
  return (
    GEOMETRY.padLeft +
    Math.min(laneCount, GEOMETRY.maxLanes) * GEOMETRY.laneWidth +
    GEOMETRY.gutterPad
  );
}

/** The widest a default graph column gets: six lanes, not `maxLanes`' twelve. Only the seed; a user
 *  drag may go past it, up to `MAX_COLUMN_WIDTH`. */
export const DEFAULT_GRAPH_LANE_CAP = 6;
