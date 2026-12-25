// Pairs the nodes of two reduced trees and lists every value that differs.

import { BLENDED, type LookNode, type LookText, type Segment, SIDES, walkBelow } from './tree';

const TOLERANCE = 1;
/** A border, a separator or a rule: a whole pixel is its whole weight. */
const HAIR = 0.25;
const HAIR_UP_TO = 4;
/** How far a node may stand from where the region puts it, each level within tolerance. */
const DRIFT = 3;

/** Icon names that differ between the two icon sets: web name to GPUI name. */
const ICONS: Record<string, string> = {};

export interface Finding {
  state: string;
  testid: string;
  attrs: Record<string, string>;
  /** Test id of the node's paired parent, which names a node too common to speak of alone. */
  under?: string;
  /** The string of the text the value belongs to. */
  text?: string;
  prop: string;
  web: string | number | null;
  gpui: string | number | null;
}

export interface Compared {
  findings: Finding[];
  /** Paired nodes. */
  nodes: number;
  /** Values looked at, equal or not. */
  values: number;
}

type Value = string | number | null;
type Put = (prop: string, web: Value, gpui: Value, tolerance?: number) => void;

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

const equals = (web: Value, gpui: Value, tolerance: number): boolean => {
  if (typeof web === 'number' && typeof gpui === 'number') return Math.abs(web - gpui) <= tolerance;
  return isColour(web) && isColour(gpui) ? colourEqual(web, gpui) : web === gpui;
};

const shown = (v: Value): Value => {
  if (typeof v === 'number') return Math.round(v * 100) / 100;
  return isColour(v) ? v.replace(BLENDED, '') : v;
};

const putter =
  (run: Run, node: LookNode, text?: string): Put =>
  (prop, web, gpui, tolerance = TOLERANCE) => {
    run.values += 1;
    if (equals(web, gpui, tolerance)) return;
    const { testid, attrs } = node;
    run.findings.push({
      state: run.state,
      testid,
      attrs,
      text,
      prop,
      web: shown(web),
      gpui: shown(gpui),
    });
  };

interface Lone {
  side: 'web' | 'gpui';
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

function pool(web: LookNode, gpui: LookNode): { web: LookNode; gpui: LookNode; lone: Lone[] } {
  const lone: Lone[] = [];
  let [left, right] = [web, gpui];
  for (;;) {
    const before = lone.length;
    [left, right] = [open('web', left, right, lone), open('gpui', right, left, lone)];
    if (lone.length === before) return { web: left, gpui: right, lone };
  }
}

/** Where two texts stand from each other, each taken from its paired parent. */
const offset = (a: LookText, b: LookText, parents: [LookNode, LookNode]) => ({
  x: Math.abs(a.x - parents[0].box.x - (b.x - parents[1].box.x)),
  y: Math.abs(a.cy - parents[0].box.y - (b.cy - parents[1].box.y)),
});

function pairTexts(parents: [LookNode, LookNode]) {
  const [web, gpui] = parents;
  const rest = [...gpui.texts];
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
  const unmatched = web.texts.filter((text) => !take(text, (other) => other.text === text.text));
  // A wrong string is one finding and not two missing texts, where both are the node's own and
  // stand at about the same place.
  const webOnly = unmatched.filter(
    (text) =>
      !!text.lifted ||
      !take(text, (other) => {
        const far = offset(text, other, parents);
        return !other.lifted && far.y <= 8 && far.x <= 24;
      }),
  );
  return { pairs, webOnly, gpuiOnly: rest };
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
      const web = at(a.segments, i as number)?.[prop] ?? null;
      const gpui = at(b.segments, j as number)?.[prop] ?? null;
      found.set(`${web} ${gpui}`, [web, gpui]);
    }
    for (const [web, gpui] of found.values()) put(`text ${prop}`, web, gpui, 0);
  }
}

function visible(
  put: Put,
  prefix: string,
  web: LookNode['cut'],
  gpui: LookNode['cut'],
  whole: [LookNode['box'], LookNode['box']],
  parents: [LookNode, LookNode],
): void {
  if (!web && !gpui) return;
  const a = web ?? whole[0];
  const b = gpui ?? whole[1];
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
  const [web, gpui] = parents;
  const found = pairTexts(parents);
  for (const text of found.webOnly) putter(run, web, text.text)('text', 'yes', 'no');
  for (const text of found.gpuiOnly) putter(run, gpui, text.text)('text', 'no', 'yes');
  for (const [a, b] of found.pairs) {
    const put = putter(run, web, a.text);
    put('text string', a.text, b.text);
    put('text left', a.x - web.box.x, b.x - gpui.box.x);
    put('text right', a.right - web.box.x, b.right - gpui.box.x);
    put('text centre y', a.cy - web.box.y, b.cy - gpui.box.y);
    put('text truncated', String(a.truncated), String(b.truncated));
    visible(put, 'text ', a.cut, b.cut, [boxOf(a), boxOf(b)], parents);
    styles(put, a, b);
  }
}

const iconName = (name: string | undefined): string | null =>
  name === undefined ? null : (ICONS[name] ?? name);

function own(run: Run, web: LookNode, gpui: LookNode, root: boolean): void {
  const put = putter(run, web);
  if (root || web.painted || gpui.painted) put('background', web.background, gpui.background);
  for (const side of SIDES) {
    const [a, b] = [web.borders[side], gpui.borders[side]];
    put(`border ${side} width`, a?.width ?? 0, b?.width ?? 0, HAIR);
    put(`border ${side} colour`, a?.colour ?? null, b?.colour ?? null);
  }
  web.radius.forEach((corner, i) => {
    put('radius', corner, gpui.radius[i] ?? 0);
  });
  put('opacity', web.opacity, gpui.opacity, 0.01);
  put('ink', web.ink, gpui.ink);
  const [a, b] = [web.attrs['data-icon'], gpui.attrs['data-icon']];
  if (a !== undefined || b !== undefined) put('icon', iconName(a), b ?? null);
}

/** `parents` are the paired parents, which positions are taken from: a shifted box is one finding,
 * not one per descendant. `roots` catch what adds up level by level within the tolerance. */
function node(
  run: Run,
  web: LookNode,
  gpui: LookNode,
  parents: [LookNode, LookNode],
  roots: [LookNode, LookNode],
  drifted: boolean,
): void {
  run.nodes += 1;
  // A masked node's content changes by itself; only its presence is looked at.
  if (web.masked || gpui.masked) return;
  const put = putter(run, web);
  const [a, b] = parents;
  const before = run.findings.length;
  const root = web === roots[0];
  put('x', web.box.x - a.box.x, gpui.box.x - b.box.x);
  put('y', web.box.y - a.box.y, gpui.box.y - b.box.y);
  let off = drifted || run.findings.length > before;
  if (!off && !root) {
    for (const axis of ['x', 'y'] as const) {
      const from = web.box[axis] - roots[0].box[axis];
      const to = gpui.box[axis] - roots[1].box[axis];
      if (Math.abs(from - to) <= DRIFT) continue;
      put(`drift ${axis}`, from, to, DRIFT);
      off = true;
    }
  }
  for (const side of ['w', 'h'] as const) {
    const thin = Math.min(web.box[side], gpui.box[side]) <= HAIR_UP_TO;
    put(side, web.box[side], gpui.box[side], thin ? HAIR : TOLERANCE);
  }
  visible(put, '', web.cut, gpui.cut, [web.box, gpui.box], parents);
  own(run, web, gpui, root);
  const found = pool(web, gpui);
  for (const { side, node: lone } of found.lone) {
    putter(run, lone)('present', side === 'web' ? 'yes' : 'no', side === 'web' ? 'no' : 'yes');
  }
  texts(run, [found.web, found.gpui]);
  for (const finding of run.findings.slice(before)) {
    if (finding.testid === web.testid) finding.under = a.testid;
  }
  children(run, found.web, found.gpui, roots, off);
}

/** Grids recycle and reorder their row nodes, so a row that names its record pairs by it. */
const alike = (web: LookNode, gpui: LookNode): boolean => {
  const [a, b] = [web.attrs['data-row'], gpui.attrs['data-row']];
  return web.testid === gpui.testid && (a === undefined || b === undefined || a === b);
};

function children(
  run: Run,
  web: LookNode,
  gpui: LookNode,
  roots: [LookNode, LookNode],
  drifted: boolean,
): void {
  const rest = [...gpui.children];
  for (const child of web.children) {
    const at = rest.findIndex((other) => alike(child, other));
    if (at < 0) putter(run, child)('present', 'yes', 'no');
    else node(run, child, rest.splice(at, 1)[0] as LookNode, [web, gpui], roots, drifted);
  }
  for (const extra of rest) putter(run, extra)('present', 'no', 'yes');
}

export function compareTrees(state: string, web: LookNode, gpui: LookNode): Compared {
  const run: Run = { state, findings: [], nodes: 0, values: 0 };
  node(run, web, gpui, [web, gpui], [web, gpui], false);
  return { findings: run.findings, nodes: run.nodes, values: run.values };
}
