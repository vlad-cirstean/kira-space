/**
 * The graph column is a column, not an overlay: its formatter returns one small `<svg>` holding only the
 * slice of the graph passing through that row's height. Pure: no Vue, no library, no DOM query beyond
 * element construction, so no lifecycle, `devicePixelRatio` handling, resize path, repaint coalescing or
 * theme subscription. It is a pure function from a row's data to an element.
 *
 * Split, like `refBadges.ts`, into a pure planning half (`planEdgePaths`/`planNode`, unit-tested in
 * `tests/unit/ui/rowSvg.spec.ts`) and a DOM-construction half (`buildRowSvg` and helpers) exercised by
 * Playwright; this repo has no jsdom/happy-dom in `bun:test`.
 *
 * `GEOMETRY` lives in `./geometry.ts`, below both this file and `columns.ts`.
 */
import { type DecorationRef, UNRESOLVED_ROW } from '@kira/git-core';
import { GEOMETRY } from './geometry.ts';
import type { EdgeSegment } from './layoutStore.ts';
import { laneClass, laneStrokeClass, type NodeKind } from './palette.ts';

const SVG_NS = 'http://www.w3.org/2000/svg';

/**
 * One row's input to `buildRowSvg`: the reused `segments` buffer and its valid count (`segmentCount`),
 * like `LayoutStore.segmentsInRow` (write by index, return a count, never reallocate), plus this row's
 * lane/colour/shape. `lane` is `undefined` for a row whose layout has not arrived (text lands before
 * lanes); `buildRowSvg` then draws an empty, correctly-sized cell rather than guessing a lane.
 */
export interface RowSlice {
  readonly row: number;
  readonly lane: number | undefined;
  readonly color: number;
  readonly laneCount: number;
  readonly nodeKind: NodeKind;
  readonly segments: readonly EdgeSegment[];
  readonly segmentCount: number;
  /** Whether this row is HEAD (or a branch `ref.isHead`, detached-HEAD included) —
   *  `graphColumn.ts`'s `readSlice` computes this the identical way `columns.ts`'s `rowMetadata`
   *  already does for the row-bold indicator (`isHeadDecoration`, below), never a second
   *  heuristic. Drives `planNode`'s own HEAD ring; does not affect `nodeKind`. */
  readonly isHead: boolean;
}

/** `dataContext.decoration.some(...)` — the single source for "is this row a stash", shared with
 *  `columns.ts`'s `rowMetadata` and `refBadges.ts`'s badge, never a second heuristic. */
export function isStashRow(decorations: readonly DecorationRef[]): boolean {
  return decorations.some((ref) => ref.kind === 'stash');
}

/** Lives in this shared module, so `graphColumn.ts`'s `readSlice` and `columns.ts`'s `rowMetadata`
 *  both import the one function rather than each defining their own
 *  — mirroring `isStashRow`'s own already-established crossing of this exact boundary. */
export function isHeadDecoration(ref: DecorationRef): boolean {
  return ref.kind === 'head' || (ref.kind === 'branch' && ref.isHead);
}

/** Rounds to 2 decimal places and drops a trailing `.00` — keeps a row's `d` attribute short
 *  (thousands of these exist on screen at once, one per rendered cell) and keeps test-expected
 *  strings predictable without depending on floating-point's exact last-bit representation. */
function fmt(value: number): string {
  return String(Math.round(value * 100) / 100);
}

/** The centre-x of a lane's own column within the gutter, clamped to the twelfth lane
 *  (`GEOMETRY.maxLanes`) rather than growing the gutter without bound — a fifty-lane repository
 *  is real (the `fan(50, …)` fixture), and letting the graph eat a panel that is short and wide
 *  is the worse failure ("the message column is what the user reads"). */
export function laneX(lane: number): number {
  const clamped = Math.min(lane, GEOMETRY.maxLanes - 1);
  return GEOMETRY.padLeft + clamped * GEOMETRY.laneWidth + GEOMETRY.laneWidth / 2;
}

/**
 * One segment's SVG path-data fragment for this row, in the row's own coordinates (y=0 top,
 * y=rowHeight bottom), never the edge's full extent.
 *
 * The shape comes from the segment's three lanes, never its kind: `fromLane` is the source node's lane,
 * `runLane` the lane on pass-through rows, `toLane` the target node's lane (`lanes.ts`; convergence patches
 * `toLane` only). Straight edges have all three equal; a branch-out has `runLane === toLane`; a
 * straight-then-converge edge has `fromLane === runLane`; a branch-out that later converges has all
 * three distinct. Cases compare `row` against `fromRow`/`toRow` (`LayoutStore.coversRow` already decided
 * the segment belongs to `row`):
 * - `row === fromRow`: the commit's row. A bezier (or straight run when the lane does not change) from the
 *   node's centre to the row's bottom, `fromLane -> runLane`. Overdrawn by `GEOMETRY.overdraw` past the
 *   bottom only; the top is the node, not a row boundary.
 * - `row === toRow` (resolved): the parent's row. Top to node centre, `runLane -> toLane` (a bend when a
 *   convergence moved the node). Overdrawn past the top only.
 * - Otherwise (pass-through, or `toRow` still `UNRESOLVED_ROW`, which "runs to the bottom of its row and
 *   stops"): a full-height `runLane` run, overdrawn at both ends so adjacent rows meet across a fractional
 *   `devicePixelRatio` without a hairline seam.
 *
 * `nodeCenterY` is the node's y (on the subject line, see `planNode`); `-overdraw` and
 * `rowHeight + overdraw` are the row's top/bottom, not the node.
 */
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

/** One `<path>` per lane colour in the row, not per segment: each covering segment's `edgeCommand` is
 *  concatenated into its colour's path, keeping a row to ~4 elements. Two different lanes sharing a colour
 *  (legal once `laneCount` exceeds the palette) share a path too: same look, one fewer element, and nothing
 *  reads lane identity back from a drawn path. */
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
  /** A filled dot (ordinary/merge's inner dot) vs. an unfilled ring (merge's outer ring, the
   *  whole of a stash's shape) — the DOM layer gives an unfilled shape the stroke-only lane class
   *  plus `fill-none`, since `laneClass` also sets `fill`. */
  readonly filled: boolean;
  readonly dashed: boolean;
  /** The HEAD ring: an unfilled ring in `--kira-info` ("you are here"), drawn in addition to the shapes
   *  `nodeKind` returns (stash/merge precedence untouched). `true` only for this shape; others leave it
   *  `undefined`, which `buildNodeElement` treats as `false`. */
  readonly isHeadRing?: boolean;
  /** The HEAD halo: a soft, filled, low-opacity disc behind the checked-out commit's node, always with
   *  `isHeadRing` (both come from `slice.isHead` in `planNode`). `buildRowSvg` paints `isHeadHalo` shapes
   *  before the row's edges, unlike every other shape: the one place paint order depends on this flag. */
  readonly isHeadHalo?: boolean;
}

/** The three node shapes: filled circle (ordinary), filled circle plus unfilled ring (merge,
 *  `store.parentsOf(row).length > 1`), unfilled dashed ring alone (stash, `decorationAt(row)` has the
 *  `stash` kind). Empty for a row with no layout yet (`slice.lane === undefined`).
 *
 *  `cy` is `nodeCenterY`, not `rowHeight / 2`: a badge line makes the row taller without moving the
 *  subject. `graphColumn.ts` passes `rowHeight - compactRowHeight / 2`, the subject line's centre in both regimes. */
export function planNode(slice: RowSlice, nodeCenterY: number): readonly NodeShapePlan[] {
  if (slice.lane === undefined) return [];
  const cx = laneX(slice.lane);
  const cy = nodeCenterY;
  const color = slice.color;

  // Three small stacked dots in the group's lane colour, checked before the HEAD
  // ring/halo logic below — a placeholder is never HEAD (`graphColumn.ts`'s `readSlice` always
  // sets `isHead: false` for a collapsed entry), so this returns before that computation rather
  // than relying on the flag alone to keep it empty.
  if (slice.nodeKind === 'collapsed') {
    const { collapsedDotRadius: r, collapsedDotGap: gap } = GEOMETRY;
    return [
      { cx, cy: cy - gap, r, color, filled: true, dashed: false },
      { cx, cy, r, color, filled: true, dashed: false },
      { cx, cy: cy + gap, r, color, filled: true, dashed: false },
    ];
  }

  // The HEAD ring is additive: appended to whichever shapes this kind returns, built once. Its own
  // `headRingRadius` (not `mergeRadius`, used by a merge-at-HEAD's merge ring at the same centre) keeps
  // both rings distinct on a merge commit at HEAD; see `geometry.ts`.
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
  // The halo, same additive shape as headRing above and always present alongside
  // it (both gated on the identical `slice.isHead`) — kept as its own array, not folded into
  // headRing, so `buildRowSvg` can paint it in a different position (under the row's own edges)
  // without needing to inspect each shape's flags to decide where it goes.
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

/** Builds one row's `<svg>`, sized to `columnWidth()` (the user-resizable `widths.value.graph`, not
 *  `slice.laneCount`: a narrowed column must clip lanes, not overflow into the message column) and
 *  `rowHeight` (the row's real height, so lanes and rows cannot drift). Lane x-coordinates are unchanged;
 *  only the box is the column's. The `clip-path` utility on `graph-svg` cuts a lane at the column's right
 *  edge (`overflow: hidden` cannot: one non-visible axis forces the other to `auto`) while letting
 *  `GEOMETRY.overdraw`'s vertical bleed through.
 *
 *  `nodeCenterY` is the row's node-anchor y (see `planNode`). */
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

  // G-UX (item 1): the HEAD halo paints UNDER the row's own edges (a soft backdrop the edges
  // still read clearly on top of); every other node shape — including the HEAD ring itself —
  // paints on top of the edges, as before.
  const nodes = planNode(slice, nodeCenterY);
  for (const plan of nodes) if (plan.isHeadHalo) svg.appendChild(buildNodeElement(plan));
  for (const plan of planEdgePaths(slice, rowHeight, nodeCenterY))
    svg.appendChild(buildPathElement(plan));
  for (const plan of nodes) if (!plan.isHeadHalo) svg.appendChild(buildNodeElement(plan));

  return svg;
}
