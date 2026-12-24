// A dump of either side, reduced to what the compare reads: boxes relative to the region, colours
// blended over what is behind them, and only what shows.

import type { MarkNode, Rect, TextNode } from '@workbench/testing/ui/driver/host.ts';
import { genericMarks } from '@workbench/testing/ui/driver/parts.ts';

export interface Dump {
  state: string;
  /** The colour behind the region; the web side states it. */
  base?: string;
  tree: MarkNode;
}

export interface LookText {
  text: string;
  x: number;
  right: number;
  cy: number;
  size: number | null;
  weight: number | null;
  family: string | null;
  colour: string;
}

export interface LookNode {
  testid: string;
  attrs: Record<string, string>;
  box: Rect;
  background: string | null;
  borders: Partial<Record<Side, { width: number; colour: string }>>;
  radius: number[];
  opacity: number;
  ink: string | null;
  texts: LookText[];
  children: LookNode[];
}

export type Side = 'top' | 'right' | 'bottom' | 'left';
export const SIDES: Side[] = ['top', 'right', 'bottom', 'left'];

const channels = (colour: string): [number, number, number, number] => {
  const at = (i: number) => Number.parseInt(colour.slice(i, i + 2), 16);
  return [at(1), at(3), at(5), colour.length > 7 ? at(7) / 255 : 1];
};

/** `colour` over the opaque `under`, so an alpha colour and its solid equal compare. */
const blend = (colour: string, under: string): string => {
  const [r, g, b, a] = channels(colour);
  const below = channels(under);
  const mix = [r, g, b].map((c, i) => Math.round(c * a + (below[i] as number) * (1 - a)));
  return `#${mix.map((c) => c.toString(16).padStart(2, '0')).join('')}`;
};

const ROLES: Record<string, string> = { Inter: 'ui', 'JetBrains Mono': 'data' };

const textOf = (node: TextNode, under: string, origin: Rect): LookText => {
  const x = node.ink?.x ?? node.box.x;
  const width = Math.min(node.ink?.w ?? node.box.w, node.box.x + node.box.w - x);
  const colours = [...new Set((node.runs ?? []).map((run) => blend(run.color, under)))].sort();
  return {
    text: node.text,
    x: x - origin.x,
    right: x + width - origin.x,
    cy: node.box.y + node.box.h / 2 - origin.y,
    size: node.font?.size ?? null,
    weight: node.font?.weight ?? null,
    family: node.font ? (ROLES[node.font.family] ?? node.font.family) : null,
    colour: colours.join(' '),
  };
};

const corners = (radius: MarkNode['radius']): number[] => {
  if (radius === undefined) return [0, 0, 0, 0];
  return typeof radius === 'number' ? [radius, radius, radius, radius] : radius;
};

const GENERIC = genericMarks();

/** What `mark` and its descendants add to their parent. A mark out of sight, or one only one side
 * names, adds its content and no node of its own. */
function collect(
  mark: MarkNode,
  under: string,
  origin: Rect,
  into: { texts: LookText[]; nodes: LookNode[] },
): void {
  const own = mark.background ? blend(mark.background, under) : null;
  const behind = own ?? under;
  const seen = mark.clip !== null && !GENERIC.has(mark.testid ?? '');
  const inner = seen ? { texts: [] as LookText[], nodes: [] as LookNode[] } : into;
  for (const child of mark.children ?? []) {
    if ('n' in child) collect(child, behind, origin, inner);
    else if (child.clip !== null && !child.echo) inner.texts.push(textOf(child, behind, origin));
  }
  if (!seen) return;
  if (mark.testid === 'editor-line') mergeLine(inner);
  into.nodes.push(nodeOf(mark, own === under ? null : own, behind, origin, inner));
}

/** Visits `from` depth first, in order; `visit` names the nodes to go into. */
export function walkNodes(
  from: readonly LookNode[],
  visit: (node: LookNode) => readonly LookNode[],
): void {
  const queue = [...from];
  for (let next = queue.shift(); next; next = queue.shift()) queue.unshift(...visit(next));
}

/** An editor line compares as one string and its set of colours: how a side cuts it into tokens
 * is its own. */
function mergeLine(line: { texts: LookText[]; nodes: LookNode[] }): void {
  const parts = [...line.texts];
  walkNodes(line.nodes, (node) => {
    parts.push(...node.texts);
    return node.children;
  });
  parts.sort((a, b) => a.x - b.x);
  line.nodes = [];
  const [first] = parts;
  if (!first) return;
  const colours = new Set(parts.flatMap((part) => part.colour.split(' ')));
  line.texts = [
    {
      ...first,
      text: parts
        .map((part) => part.text)
        .join('')
        .replaceAll('\u00a0', ' '),
      right: Math.max(...parts.map((part) => part.right)),
      colour: [...colours].sort().join(' '),
    },
  ];
}

function nodeOf(
  mark: MarkNode,
  background: string | null,
  behind: string,
  origin: Rect,
  inner: { texts: LookText[]; nodes: LookNode[] },
): LookNode {
  const borders: LookNode['borders'] = {};
  for (const side of SIDES) {
    const edge = mark.borders?.[side];
    if (edge) borders[side] = { width: edge.width, colour: blend(edge.color, behind) };
  }
  return {
    testid: mark.testid ?? '(root)',
    attrs: mark.attrs ?? {},
    box: { ...mark.box, x: mark.box.x - origin.x, y: mark.box.y - origin.y },
    background,
    borders,
    radius: corners(mark.radius),
    opacity: mark.opacity ?? 1,
    ink: mark.ink ? blend(mark.ink, behind) : null,
    texts: inner.texts,
    children: inner.nodes,
  };
}

export function reduce(dump: Dump, base: string): LookNode {
  const into = { texts: [] as LookText[], nodes: [] as LookNode[] };
  // The region itself is the root, whatever its test id: both sides have it.
  const root: MarkNode = { ...dump.tree, testid: undefined, clip: dump.tree.box };
  collect(root, base, dump.tree.box, into);
  return into.nodes[0] as LookNode;
}
