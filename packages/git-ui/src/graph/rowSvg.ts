/** The graph column's formatter returns one small `<svg>` per row. Pure (no Vue, library or DOM query beyond
 *  construction): a planning half (`planEdgePaths`/`planNode`, unit-tested) and a DOM half (`buildRowSvg`, Playwright
 *  only). */
import { type DecorationRef, UNRESOLVED_ROW } from '@kira/git-core';
import { GEOMETRY } from './geometry.ts';
import type { EdgeSegment } from './layoutStore.ts';
import { laneClass, laneStrokeClass, type NodeKind } from './palette.ts';

const SVG_NS = 'http://www.w3.org/2000/svg';

/** One row's input to `buildRowSvg`: the reused `segments` buffer plus `segmentCount`. `lane` is `undefined` before
 *  the layout arrives: draws an empty, correctly-sized cell. */
export interface RowSlice {
  readonly row: number;
  readonly lane: number | undefined;
  readonly color: number;
  readonly laneCount: number;
  readonly nodeKind: NodeKind;
  readonly segments: readonly EdgeSegment[];
  readonly segmentCount: number;
  /** HEAD (or `ref.isHead`, detached included), computed as `columns.ts`'s `rowMetadata` does (`isHeadDecoration`).
   *  Drives `planNode`'s HEAD ring; not `nodeKind`. */
  readonly isHead: boolean;
}

/** `dataContext.decoration.some(...)` — the single source for "is this row a stash", shared with
 *  `columns.ts`'s `rowMetadata` and `refBadges.ts`'s badge, never a second heuristic. */
export function isStashRow(decorations: readonly DecorationRef[]): boolean {
  return decorations.some((ref) => ref.kind === 'stash');
}

/** Shared so `graphColumn.ts` and `columns.ts` import one function. */
export function isHeadDecoration(ref: DecorationRef): boolean {
  return ref.kind === 'head' || (ref.kind === 'branch' && ref.isHead);
}

/** Rounds to 2 decimals, drops a trailing `.00`: keeps `d` attributes short (thousands on screen) and test strings
 *  stable. */
function fmt(value: number): string {
  return String(Math.round(value * 100) / 100);
}

/** Lane centre-x, clamped to `GEOMETRY.maxLanes`: a fifty-lane repo is real, and letting the graph eat a short, wide
 *  panel is the worse failure. */
export function laneX(lane: number): number {
  const clamped = Math.min(lane, GEOMETRY.maxLanes - 1);
  return GEOMETRY.padLeft + clamped * GEOMETRY.laneWidth + GEOMETRY.laneWidth / 2;
}

/** One segment's SVG path fragment in row coordinates (y=0 top). Shape comes from the three lanes: `fromLane` (source node), `runLane` (pass-through), `toLane` (target; convergence patches only this).
 *  - `row === fromRow`: node centre to bottom, `fromLane -> runLane`; overdrawn past the bottom only.
 *  - `row === toRow` (resolved): top to node centre, `runLane -> toLane`; overdrawn past the top only.
 *  - Otherwise: full-height `runLane` run, overdrawn at both ends so rows meet across a fractional `devicePixelRatio` without a seam.
 *  `nodeCenterY` is the node's y (subject line). */
export function edgeCommand(
  segment: EdgeSegment,
  row: number,
  rowHeight: number,
  nodeCenterY: number,
): string {
  const overdraw = GEOMETRY.overdraw;

  if (row === segment.fromRow) {
    return bendCommand(
      laneX(segment.fromLane),
      laneX(segment.runLane),
      nodeCenterY,
      rowHeight + overdraw,
    );
  }

  const isEnd = segment.toRow !== UNRESOLVED_ROW && row === segment.toRow;
  if (isEnd) {
    return bendCommand(laneX(segment.runLane), laneX(segment.toLane), -overdraw, nodeCenterY);
  }
  const x = laneX(segment.runLane);
  return `M${fmt(x)},${fmt(-overdraw)} V${fmt(rowHeight + overdraw)}`;
}

/** A vertical run at `xFrom` when the lane does not change, else a bezier from `(xFrom, yStart)`
 *  to `(xTo, yEnd)` with the transition spread across the whole span. */
function bendCommand(xFrom: number, xTo: number, yStart: number, yEnd: number): string {
  if (xFrom === xTo) return `M${fmt(xFrom)},${fmt(yStart)} V${fmt(yEnd)}`;
  const midY = (yStart + yEnd) / 2;
  return (
    `M${fmt(xFrom)},${fmt(yStart)} ` +
    `C${fmt(xFrom)},${fmt(midY)} ${fmt(xTo)},${fmt(midY)} ${fmt(xTo)},${fmt(yEnd)}`
  );
}

interface EdgePathPlan {
  readonly color: number;
  readonly d: string;
}

/** One `<path>` per lane colour, not per segment (~4 elements per row); lanes sharing a colour share a path, as
 *  nothing reads lane identity back. */
function planEdgePaths(
  slice: RowSlice,
  rowHeight: number,
  nodeCenterY: number,
): readonly EdgePathPlan[] {
  const commandsByColor = new Map<number, string[]>();
  for (let i = 0; i < slice.segmentCount; i++) {
    const segment = slice.segments[i] as EdgeSegment;
    const command = edgeCommand(segment, slice.row, rowHeight, nodeCenterY);
    const existing = commandsByColor.get(segment.color);
    if (existing) existing.push(command);
    else commandsByColor.set(segment.color, [command]);
  }
  return Array.from(commandsByColor, ([color, commands]) => ({ color, d: commands.join(' ') }));
}

export interface NodeShapePlan {
  readonly cx: number;
  readonly cy: number;
  readonly r: number;
  readonly color: number;
  /** Filled dot vs unfilled ring (merge's outer ring, a stash's whole shape); the DOM layer adds the stroke-only lane
   *  class plus `fill-none`. */
  readonly filled: boolean;
  readonly dashed: boolean;
  /** HEAD ring: unfilled `--kira-info` ring added to the `nodeKind` shapes; `true` only here, else `undefined`. */
  readonly isHeadRing?: boolean;
  /** HEAD halo: soft disc behind the checked-out node, always with `isHeadRing`; `buildRowSvg` paints it before the
   *  edges, the only paint-order exception. */
  readonly isHeadHalo?: boolean;
}

/** Node shapes: filled circle (ordinary), circle plus ring (merge), dashed ring (stash). Empty before layout. `cy` is
 *  `nodeCenterY`, not `rowHeight / 2`: a badge line makes the row taller without moving the subject. */
export function planNode(slice: RowSlice, nodeCenterY: number): readonly NodeShapePlan[] {
  if (slice.lane === undefined) return [];
  const cx = laneX(slice.lane);
  const cy = nodeCenterY;
  const color = slice.color;

  // Three stacked dots in the group's lane colour; returns before the HEAD logic since a placeholder is never HEAD.
  if (slice.nodeKind === 'collapsed') {
    const { collapsedDotRadius: r, collapsedDotGap: gap } = GEOMETRY;
    return [
      { cx, cy: cy - gap, r, color, filled: true, dashed: false },
      { cx, cy, r, color, filled: true, dashed: false },
      { cx, cy: cy + gap, r, color, filled: true, dashed: false },
    ];
  }

  // HEAD ring is additive; its own `headRingRadius` (not `mergeRadius`) keeps both rings distinct on a merge at HEAD.
  const headRing: NodeShapePlan[] = slice.isHead
    ? [
        {
          cx,
          cy,
          r: GEOMETRY.headRingRadius,
          color,
          filled: false,
          dashed: false,
          isHeadRing: true,
        },
      ]
    : [];
  // Halo is a separate array so `buildRowSvg` can paint it under the edges without inspecting shape flags.
  const headHalo: NodeShapePlan[] = slice.isHead
    ? [
        {
          cx,
          cy,
          r: GEOMETRY.headHaloRadius,
          color,
          filled: true,
          dashed: false,
          isHeadHalo: true,
        },
      ]
    : [];

  if (slice.nodeKind === 'stash') {
    return [
      ...headHalo,
      { cx, cy, r: GEOMETRY.nodeRadius, color, filled: false, dashed: true },
      ...headRing,
    ];
  }

  const dot: NodeShapePlan = { cx, cy, r: GEOMETRY.nodeRadius, color, filled: true, dashed: false };
  if (slice.nodeKind === 'merge') {
    const ring: NodeShapePlan = {
      cx,
      cy,
      r: GEOMETRY.mergeRadius,
      color,
      filled: false,
      dashed: false,
    };
    return [...headHalo, dot, ring, ...headRing];
  }
  return [...headHalo, dot, ...headRing];
}

function buildPathElement(plan: EdgePathPlan): SVGPathElement {
  const path = document.createElementNS(SVG_NS, 'path');
  // `fill-none`: an unfilled path would auto-close into a shape.
  path.setAttribute('class', `${laneStrokeClass(plan.color)} fill-none`);
  path.setAttribute('d', plan.d);
  path.setAttribute('stroke-width', String(GEOMETRY.strokeWidth));
  return path;
}

function buildNodeElement(plan: NodeShapePlan): SVGCircleElement {
  const circle = document.createElementNS(SVG_NS, 'circle');
  circle.setAttribute('cx', fmt(plan.cx));
  circle.setAttribute('cy', fmt(plan.cy));
  circle.setAttribute('r', fmt(plan.r));

  // G-UX (item 1): the HEAD halo, like the HEAD ring below, is never lane-coloured —
  // `fill-info/15` paints it in `--kira-info` at low opacity.
  if (plan.isHeadHalo) {
    circle.setAttribute('class', 'fill-info/15');
    return circle;
  }

  // The HEAD ring is never lane-coloured: `stroke-info` paints it in `--kira-info`, so it skips `laneClass`.
  if (plan.isHeadRing) {
    circle.setAttribute('class', 'stroke-info fill-none');
    circle.setAttribute('stroke-width', String(GEOMETRY.headRingStrokeWidth));
    return circle;
  }

  circle.setAttribute(
    'class',
    plan.filled ? laneClass(plan.color) : `${laneStrokeClass(plan.color)} fill-none`,
  );
  if (!plan.filled) circle.setAttribute('stroke-width', String(GEOMETRY.strokeWidth));
  if (plan.dashed) {
    circle.setAttribute('stroke-dasharray', `${GEOMETRY.strokeWidth} ${GEOMETRY.strokeWidth}`);
  }
  return circle;
}

/** Builds one row's `<svg>`, sized to `columnWidth()` (user-resizable, not `laneCount`) so a narrowed column clips
 *  lanes. `clip-path` on `graph-svg` cuts at the right edge while letting `GEOMETRY.overdraw` bleed vertically
 *  (`overflow: hidden` cannot: one non-visible axis forces the other to `auto`). */
export function buildRowSvg(
  slice: RowSlice,
  rowHeight: number,
  nodeCenterY: number,
  width: number,
): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('data-testid', 'graph-svg');
  svg.setAttribute('class', 'block overflow-visible [clip-path:inset(-2px_0)]');
  svg.setAttribute('width', String(width));
  svg.setAttribute('height', String(rowHeight));
  svg.setAttribute('viewBox', `0 0 ${width} ${rowHeight}`);

  // HEAD halo paints under the row's edges; every other shape paints on top.
  const nodes = planNode(slice, nodeCenterY);
  for (const plan of nodes) if (plan.isHeadHalo) svg.appendChild(buildNodeElement(plan));
  for (const plan of planEdgePaths(slice, rowHeight, nodeCenterY))
    svg.appendChild(buildPathElement(plan));
  for (const plan of nodes) if (!plan.isHeadHalo) svg.appendChild(buildNodeElement(plan));

  return svg;
}
