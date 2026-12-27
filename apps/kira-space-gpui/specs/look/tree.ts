// A dump, reduced to what the compare reads: boxes relative to the region, colours
// blended over what is behind them, and only what shows.

import { FONT_FAMILIES } from '@workbench/testing/screenshots/fontFamilies.ts';
import type { MarkNode, Rect, TextNode } from '@workbench/testing/ui/driver/host.ts';

export interface Dump {
  state: string;
  /** The colour behind the region. */
  base?: string;
  tree: MarkNode;
}

/** How one stretch of a text is set. */
export interface Segment {
  start: number;
  end: number;
  colour: string;
  size: number | null;
  weight: number | null;
  family: string | null;
}

export interface LookText {
  text: string;
  x: number;
  right: number;
  cy: number;
  /** What shows of it, when a clip cuts it. */
  cut: Rect | null;
  truncated: boolean;
  segments: Segment[];
  /** Came up from a node only this side has. */
  lifted?: boolean;
}

export interface LookNode {
  testid: string;
  attrs: Record<string, string>;
  box: Rect;
  /** What shows of the box, when a clip cuts it. */
  cut: Rect | null;
  /** The colour the content stands on, and whether the node itself paints any of it. */
  background: string;
  painted: boolean;
  borders: Partial<Record<Side, { width: number; colour: string }>>;
  radius: number[];
  opacity: number;
  ink: string | null;
  masked: boolean;
  texts: LookText[];
  children: LookNode[];
}

export type Side = 'top' | 'right' | 'bottom' | 'left';
export const SIDES: Side[] = ['top', 'right', 'bottom', 'left'];

/** Ends a colour that alpha took part in, which rounding may put one step off. */
export const BLENDED = '~';

const channels = (colour: string): [number, number, number, number] => {
  const at = (i: number) => Number.parseInt(colour.slice(i, i + 2), 16);
  const alpha = colour.length > 8 && colour[7] !== BLENDED;
  return [at(1), at(3), at(5), alpha ? at(7) / 255 : 1];
};

/** `colour` over the opaque `under`, so an alpha colour and its solid equal compare. */
const blend = (colour: string, under: string): string => {
  const [r, g, b, a] = channels(colour);
  const below = channels(under);
  const mix = [r, g, b].map((c, i) => Math.round(c * a + (below[i] as number) * (1 - a)));
  const alpha = a < 1 || colour.endsWith(BLENDED);
  return `#${mix.map((c) => c.toString(16).padStart(2, '0')).join('')}${alpha ? BLENDED : ''}`;
};

const veiled = (under: string, veil: string[] | undefined): string =>
  (veil ?? []).reduce((below, colour) => blend(colour, below), under);

const ROLES: Record<string, string> = {
  [FONT_FAMILIES.ui]: 'ui',
  [FONT_FAMILIES.data]: 'data',
  // The data font the appearance setting names; the look draws it as the data face.
  Menlo: 'data',
};

const relative = (rect: Rect, origin: Rect): Rect => ({
  x: rect.x - origin.x,
  y: rect.y - origin.y,
  w: rect.w,
  h: rect.h,
});

/** The visible part of `box`, when it is not the whole of it. */
const cutOf = (box: Rect, clip: Rect, origin: Rect): Rect | null => {
  const same = (['x', 'y', 'w', 'h'] as const).every((k) => Math.abs(box[k] - clip[k]) <= 0.5);
  return same ? null : relative(clip, origin);
};

const textOf = (node: TextNode, under: string, origin: Rect): LookText => {
  const x = node.ink?.x ?? node.box.x;
  const width = Math.min(node.ink?.w ?? node.box.w, node.box.x + node.box.w - x);
  const across = (rect: Rect): Rect => {
    const left = Math.max(rect.x, x);
    return { ...rect, x: left, w: Math.max(0, Math.min(rect.x + rect.w, x + width) - left) };
  };
  const behind = veiled(under, node.veil);
  const segments = (node.runs ?? []).map((run) => {
    const family = run.family ?? node.font?.family;
    return {
      start: run.start,
      end: run.end,
      colour: blend(run.color, behind),
      size: run.size ?? node.font?.size ?? null,
      weight: run.weight ?? node.font?.weight ?? null,
      family: family ? (ROLES[family] ?? family) : null,
    };
  });
  return {
    // White space collapses as CSS does, narrow no-break spaces included.
    text: (node.shown ?? node.text).replace(/\s+/g, ' '),
    x: x - origin.x,
    right: x + width - origin.x,
    cy: node.box.y + node.box.h / 2 - origin.y,
    cut: node.clip ? cutOf(across(node.box), across(node.clip), origin) : null,
    truncated: node.truncated ?? false,
    segments,
  };
};

/** Whether the edge at `side` is inside what shows of the box. */
const inSight = ({ box, clip }: MarkNode, side: Side): boolean => {
  if (!clip) return false;
  if (side === 'top') return clip.y < box.y + 1;
  if (side === 'left') return clip.x < box.x + 1;
  if (side === 'right') return clip.x + clip.w > box.x + box.w - 1;
  return clip.y + clip.h > box.y + box.h - 1;
};

const corners = (radius: MarkNode['radius']): number[] => {
  if (radius === undefined) return [0, 0, 0, 0];
  return typeof radius === 'number' ? [radius, radius, radius, radius] : radius;
};

/** Test ids that only wrap or tag content: the compare looks through them. */
const GENERIC: ReadonlySet<string> = new Set([
  'menu-label',
  'graph-edge',
  'graph-node',
  'text-mark',
  'diff-hidden-link',
  'icon-svg',
  'diagram-svg',
  'diagram-label',
  'rich-image',
  'rich-bold',
  'truncated-text',
  'popover-text',
  'colorized-token',
  'field-label',
  'ansi-span',
  'api-approval-token',
  'filter-label',
  'console-input',
]);

interface Into {
  texts: LookText[];
  nodes: LookNode[];
  /** Marks that paint, but are looked through: nothing compares what they paint. */
  skipped: string[];
}

/** What `mark` and its descendants add to their parent. A mark out of sight, or one only one side
 * names, adds its content and no node of its own. */
function collect(mark: MarkNode, under: string, origin: Rect, into: Into): void {
  if ((mark.opacity ?? 1) <= 0.01 || mark.clear || mark.hidden) return;
  const below = veiled(under, mark.veil);
  const own = mark.background ? blend(mark.background, below) : null;
  const behind = own ?? below;
  const generic = GENERIC.has(mark.testid ?? '');
  const seen = mark.clip !== null && !generic;
  const inner: Into = seen ? { texts: [], nodes: [], skipped: into.skipped } : into;
  for (const child of mark.children ?? []) {
    if ('n' in child) collect(child, behind, origin, inner);
    else if (child.clip !== null && !child.echo) inner.texts.push(textOf(child, behind, origin));
  }
  if (generic && (own || mark.borders)) into.skipped.push(mark.testid as string);
  if (!seen) return;
  if (mark.testid === 'editor-line') mergeLine(inner);
  into.nodes.push(nodeOf(mark, own !== null, behind, origin, inner));
}

/** {@link walkNodes} over everything under `node`. */
export const walkBelow = (node: LookNode, visit: (node: LookNode) => readonly LookNode[]): void =>
  walkNodes(node.children, visit);

/** Visits `from` depth first, in order; `visit` names the nodes to go into. */
function walkNodes(
  from: readonly LookNode[],
  visit: (node: LookNode) => readonly LookNode[],
): void {
  const queue = [...from];
  for (let next = queue.shift(); next; next = queue.shift()) queue.unshift(...visit(next));
}

/** An editor line compares as one string, coloured character by character: how a side cuts it
 * into tokens is its own. */
function mergeLine(line: Into): void {
  const parts = [...line.texts];
  walkNodes(line.nodes, (node) => {
    parts.push(...node.texts);
    return node.children;
  });
  parts.sort((a, b) => a.x - b.x);
  line.nodes = [];
  const [first] = parts;
  if (!first) return;
  let text = '';
  const segments: Segment[] = [];
  for (const part of parts) {
    const at = text.length;
    for (const segment of part.segments)
      segments.push({ ...segment, start: segment.start + at, end: segment.end + at });
    text += part.text;
  }
  line.texts = [
    {
      ...first,
      text: text.replaceAll('\u00a0', ' '),
      right: Math.max(...parts.map((part) => part.right)),
      truncated: parts.some((part) => part.truncated),
      segments,
    },
  ];
}

function nodeOf(
  mark: MarkNode,
  painted: boolean,
  behind: string,
  origin: Rect,
  inner: Into,
): LookNode {
  const borders: LookNode['borders'] = {};
  for (const side of SIDES) {
    const edge = mark.borders?.[side];
    if (edge && inSight(mark, side))
      borders[side] = { width: edge.width, colour: blend(edge.color, behind) };
  }
  return {
    testid: mark.testid ?? '(root)',
    attrs: mark.attrs ?? {},
    box: relative(mark.box, origin),
    cut: mark.clip ? cutOf(mark.box, mark.clip, origin) : null,
    background: behind,
    painted,
    borders,
    radius: corners(mark.radius),
    opacity: mark.opacity ?? 1,
    ink: mark.ink ? blend(mark.ink, behind) : null,
    masked: mark.masked ?? false,
    texts: inner.texts,
    children: inner.nodes,
  };
}

export function reduce(dump: Dump): { root: LookNode; skipped: string[] } {
  const into: Into = { texts: [], nodes: [], skipped: [] };
  // The region itself is the root, whatever its test id: both sides have it.
  const root: MarkNode = { ...dump.tree, testid: undefined, clip: dump.tree.box, opacity: 1 };
  collect(root, dump.base ?? '#000000', dump.tree.box, into);
  return { root: into.nodes[0] as LookNode, skipped: into.skipped };
}
