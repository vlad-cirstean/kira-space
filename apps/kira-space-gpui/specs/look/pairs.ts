// Pairs the nodes of two reduced trees and lists every value that differs.

import { BLENDED, type LookNode, type LookText, type Segment, SIDES, walkBelow } from './tree';

const TOLERANCE = 1;
/** A border, a separator or a rule: a whole pixel is its whole weight. */
const HAIR = 0.25;
const HAIR_UP_TO = 4;
/** How far a node may stand from where the region puts it, each level within tolerance. */
const DRIFT = 3;

export interface Finding {
  state: string;
  testid: string;
  attrs: Record<string, string>;
  /** Test id of the node's paired parent, which names a node too common to speak of alone. */
  under?: string;
  /** The string of the text the value belongs to. */
  text?: string;
  prop: string;
  left: string | number | null;
  right: string | number | null;
}

export interface Compared {
  findings: Finding[];
  /** Paired nodes. */
  nodes: number;
  /** Values looked at, equal or not. */
  values: number;
}

type Value = string | number | null;
type Put = (prop: string, left: Value, right: Value, tolerance?: number) => void;

interface Run extends Compared {
  state: string;
}

// A label such as "#1 Orders" is text, not a colour.
const isColour = (v: Value): v is string =>
  typeof v === 'string' && /^#[0-9a-f]{6}(?:[0-9a-f]{2})?~?$/i.test(v);

const colourEqual = (a: string, b: string): boolean => {
  const slack = a.endsWith(BLENDED) || b.endsWith(BLENDED) ? 1 : 0;
  return [1, 3, 5].every(
    (i) =>
      Math.abs(Number.parseInt(a.slice(i, i + 2), 16) - Number.parseInt(b.slice(i, i + 2), 16)) <=
      slack,
  );
};

const equals = (left: Value, right: Value, tolerance: number): boolean => {
  if (typeof left === 'number' && typeof right === 'number')
    return Math.abs(left - right) <= tolerance;
  return isColour(left) && isColour(right) ? colourEqual(left, right) : left === right;
};

const shown = (v: Value): Value => {
  if (typeof v === 'number') return Math.round(v * 100) / 100;
  return isColour(v) ? v.replace(BLENDED, '') : v;
};

const putter =
  (run: Run, node: LookNode, text?: string): Put =>
  (prop, left, right, tolerance = TOLERANCE) => {
    run.values += 1;
    if (equals(left, right, tolerance)) return;
    const { testid, attrs } = node;
    run.findings.push({
      state: run.state,
      testid,
      attrs,
      text,
      prop,
      left: shown(left),
      right: shown(right),
    });
  };

interface Lone {
  side: 'left' | 'right';
  node: LookNode;
}

/** A node whose test id the other side lacks altogether, or holds only deeper down, gives its
 * children and texts to its parent, so a wrapper only one side has is one finding and not its
 * whole subtree. A node the other side holds somewhere under the paired parent stays. */
function open(side: Lone['side'], parent: LookNode, other: LookNode, lone: Lone[]): LookNode {
  const direct = new Set(other.children.map((child) => child.testid));
  const anywhere = new Set<string>();
  walkBelow(other, (child) => {
    anywhere.add(child.testid);
    return child.children;
  });
  const kept: LookNode[] = [];
  const texts = [...parent.texts];
  walkBelow(parent, (node) => {
    // A lone leaf stays: a wrapper on the other side may still give its pair.
    const leaf = node.children.length + node.texts.length === 0;
    if (direct.has(node.testid) || anywhere.has(node.testid) || leaf) {
      kept.push(node);
      return [];
    }
    lone.push({ side, node });
    texts.push(...node.texts.map((text) => ({ ...text, lifted: true })));
    return node.children;
  });
  return { ...parent, children: kept, texts };
}

function pool(left: LookNode, right: LookNode): { left: LookNode; right: LookNode; lone: Lone[] } {
  const lone: Lone[] = [];
  let [a, b] = [left, right];
  for (;;) {
    const before = lone.length;
    [a, b] = [open('left', a, b, lone), open('right', b, a, lone)];
    if (lone.length === before) return { left: a, right: b, lone };
  }
}

/** Where two texts stand from each other, each taken from its paired parent. */
const offset = (a: LookText, b: LookText, parents: [LookNode, LookNode]) => ({
  x: Math.abs(a.x - parents[0].box.x - (b.x - parents[1].box.x)),
  y: Math.abs(a.cy - parents[0].box.y - (b.cy - parents[1].box.y)),
});

function pairTexts(parents: [LookNode, LookNode]) {
  const [left, right] = parents;
  const rest = [...right.texts];
  const pairs: [LookText, LookText][] = [];
  const take = (text: LookText, wanted: (other: LookText) => boolean): boolean => {
    let best = -1;
    let distance = Number.POSITIVE_INFINITY;
    rest.forEach((other, i) => {
      if (!wanted(other)) return;
      const far = offset(text, other, parents);
      if (far.x + far.y >= distance) return;
      [best, distance] = [i, far.x + far.y];
    });
    if (best < 0) return false;
    pairs.push([text, rest.splice(best, 1)[0] as LookText]);
    return true;
  };
  const unmatched = left.texts.filter((text) => !take(text, (other) => other.text === text.text));
  // A wrong string is one finding and not two missing texts, where both are the node's own and
  // stand at about the same place.
  const leftOnly = unmatched.filter(
    (text) =>
      !!text.lifted ||
      !take(text, (other) => {
        const far = offset(text, other, parents);
        return !other.lifted && far.y <= 8 && far.x <= 24;
      }),
  );
  return { pairs, leftOnly, rightOnly: rest };
}

type SegmentProp = 'colour' | 'size' | 'weight' | 'family';
const SEGMENT_PROPS: SegmentProp[] = ['colour', 'size', 'weight', 'family'];

const at = (segments: Segment[], index: number): Segment | undefined =>
  segments.find((segment) => segment.start <= index && index < segment.end);

/** Colour and font, character by character where both sides draw the same string: each pair of
 * values that differs is one finding. */
function styles(put: Put, a: LookText, b: LookText): void {
  const places =
    a.text === b.text ? [...a.text.matchAll(/\S/g)].map((match) => [match.index, match.index]) : [];
  if (places.length === 0) places.push([a.segments[0]?.start ?? 0, b.segments[0]?.start ?? 0]);
  for (const prop of SEGMENT_PROPS) {
    const found = new Map<string, [Value, Value]>();
    for (const [i, j] of places) {
      const left = at(a.segments, i as number)?.[prop] ?? null;
      const right = at(b.segments, j as number)?.[prop] ?? null;
      found.set(`${left} ${right}`, [left, right]);
    }
    for (const [left, right] of found.values()) put(`text ${prop}`, left, right, 0);
  }
}

function visible(
  put: Put,
  prefix: string,
  left: LookNode['cut'],
  right: LookNode['cut'],
  whole: [LookNode['box'], LookNode['box']],
  parents: [LookNode, LookNode],
): void {
  if (!left && !right) return;
  const a = left ?? whole[0];
  const b = right ?? whole[1];
  put(`${prefix}visible x`, a.x - parents[0].box.x, b.x - parents[1].box.x);
  put(`${prefix}visible y`, a.y - parents[0].box.y, b.y - parents[1].box.y);
  put(`${prefix}visible w`, a.w, b.w);
  put(`${prefix}visible h`, a.h, b.h);
}

const boxOf = (text: LookText): LookNode['box'] => ({
  x: text.x,
  y: text.cy,
  w: text.right - text.x,
  h: 0,
});

function texts(run: Run, parents: [LookNode, LookNode]): void {
  const [left, right] = parents;
  const found = pairTexts(parents);
  for (const text of found.leftOnly) putter(run, left, text.text)('text', 'yes', 'no');
  for (const text of found.rightOnly) putter(run, right, text.text)('text', 'no', 'yes');
  for (const [a, b] of found.pairs) {
    const put = putter(run, left, a.text);
    put('text string', a.text, b.text);
    put('text left', a.x - left.box.x, b.x - right.box.x);
    put('text right', a.right - left.box.x, b.right - right.box.x);
    put('text centre y', a.cy - left.box.y, b.cy - right.box.y);
    put('text truncated', String(a.truncated), String(b.truncated));
    visible(put, 'text ', a.cut, b.cut, [boxOf(a), boxOf(b)], parents);
    styles(put, a, b);
  }
}

function own(run: Run, left: LookNode, right: LookNode, root: boolean): void {
  const put = putter(run, left);
  if (root || left.painted || right.painted) put('background', left.background, right.background);
  for (const side of SIDES) {
    const [a, b] = [left.borders[side], right.borders[side]];
    put(`border ${side} width`, a?.width ?? 0, b?.width ?? 0, HAIR);
    put(`border ${side} colour`, a?.colour ?? null, b?.colour ?? null);
  }
  left.radius.forEach((corner, i) => {
    put('radius', corner, right.radius[i] ?? 0);
  });
  put('opacity', left.opacity, right.opacity, 0.01);
  put('ink', left.ink, right.ink);
  const [a, b] = [left.attrs['data-icon'], right.attrs['data-icon']];
  if (a !== undefined || b !== undefined) put('icon', a ?? null, b ?? null);
}

/** `parents` are the paired parents, which positions are taken from: a shifted box is one finding,
 * not one per descendant. `roots` catch what adds up level by level within the tolerance. */
function node(
  run: Run,
  left: LookNode,
  right: LookNode,
  parents: [LookNode, LookNode],
  roots: [LookNode, LookNode],
  drifted: boolean,
): void {
  run.nodes += 1;
  // A masked node's content changes by itself; only its presence is looked at.
  if (left.masked || right.masked) return;
  const put = putter(run, left);
  const [a, b] = parents;
  const before = run.findings.length;
  const root = left === roots[0];
  put('x', left.box.x - a.box.x, right.box.x - b.box.x);
  put('y', left.box.y - a.box.y, right.box.y - b.box.y);
  let off = drifted || run.findings.length > before;
  if (!off && !root) {
    for (const axis of ['x', 'y'] as const) {
      const from = left.box[axis] - roots[0].box[axis];
      const to = right.box[axis] - roots[1].box[axis];
      if (Math.abs(from - to) <= DRIFT) continue;
      put(`drift ${axis}`, from, to, DRIFT);
      off = true;
    }
  }
  for (const side of ['w', 'h'] as const) {
    const thin = Math.min(left.box[side], right.box[side]) <= HAIR_UP_TO;
    put(side, left.box[side], right.box[side], thin ? HAIR : TOLERANCE);
  }
  visible(put, '', left.cut, right.cut, [left.box, right.box], parents);
  own(run, left, right, root);
  const found = pool(left, right);
  for (const { side, node: lone } of found.lone) {
    putter(run, lone)('present', side === 'left' ? 'yes' : 'no', side === 'left' ? 'no' : 'yes');
  }
  texts(run, [found.left, found.right]);
  for (const finding of run.findings.slice(before)) {
    if (finding.testid === left.testid) finding.under = a.testid;
  }
  children(run, found.left, found.right, roots, off);
}

/** Grids recycle and reorder their row nodes, so a row that names its record pairs by it. */
const alike = (left: LookNode, right: LookNode): boolean => {
  const [a, b] = [left.attrs['data-row'], right.attrs['data-row']];
  return left.testid === right.testid && (a === undefined || b === undefined || a === b);
};

function children(
  run: Run,
  left: LookNode,
  right: LookNode,
  roots: [LookNode, LookNode],
  drifted: boolean,
): void {
  const rest = [...right.children];
  for (const child of left.children) {
    const at = rest.findIndex((other) => alike(child, other));
    if (at < 0) putter(run, child)('present', 'yes', 'no');
    else node(run, child, rest.splice(at, 1)[0] as LookNode, [left, right], roots, drifted);
  }
  for (const extra of rest) putter(run, extra)('present', 'no', 'yes');
}

export function compareTrees(state: string, left: LookNode, right: LookNode): Compared {
  const run: Run = { state, findings: [], nodes: 0, values: 0 };
  node(run, left, right, [left, right], [left, right], false);
  return { findings: run.findings, nodes: run.nodes, values: run.values };
}
