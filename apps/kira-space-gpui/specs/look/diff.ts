// Pairs the nodes of two reduced trees and lists every value that differs.

import { type LookNode, type LookText, SIDES } from './tree';

const TOLERANCE = 1;

export interface Finding {
  state: string;
  testid: string;
  attrs: Record<string, string>;
  /** The string of the text the value belongs to. */
  text?: string;
  prop: string;
  web: string | number | null;
  gpui: string | number | null;
}

type Value = string | number | null;
type Put = (prop: string, web: Value, gpui: Value, tolerance?: number) => void;

const putter =
  (out: Finding[], state: string, node: LookNode, text?: string): Put =>
  (prop, web, gpui, tolerance = TOLERANCE) => {
    const equal =
      typeof web === 'number' && typeof gpui === 'number'
        ? Math.abs(web - gpui) <= tolerance
        : web === gpui;
    if (equal) return;
    const round = (v: Value) => (typeof v === 'number' ? Math.round(v * 100) / 100 : v);
    const { testid, attrs } = node;
    out.push({ state, testid, attrs, text, prop, web: round(web), gpui: round(gpui) });
  };

interface Lone {
  side: 'web' | 'gpui';
  node: LookNode;
}

/** A node whose test id the other side lacks gives its children and texts to its parent, so a
 * wrapper only one side has is one finding and not its whole subtree. */
function open(side: Lone['side'], parent: LookNode, other: Set<string>, lone: Lone[]): LookNode {
  const children: LookNode[] = [];
  const texts = [...parent.texts];
  for (const child of parent.children) {
    // A lone leaf stays: a wrapper on the other side may still give its pair.
    if (other.has(child.testid) || child.children.length + child.texts.length === 0) {
      children.push(child);
      continue;
    }
    lone.push({ side, node: child });
    const opened = open(side, child, other, lone);
    children.push(...opened.children);
    texts.push(...opened.texts);
  }
  return { ...parent, children, texts };
}

function pool(web: LookNode, gpui: LookNode): { web: LookNode; gpui: LookNode; lone: Lone[] } {
  const lone: Lone[] = [];
  let [left, right] = [web, gpui];
  for (;;) {
    const ids = (parent: LookNode) => new Set(parent.children.map((child) => child.testid));
    const [inLeft, inRight] = [ids(left), ids(right)];
    const before = lone.length;
    [left, right] = [open('web', left, inRight, lone), open('gpui', right, inLeft, lone)];
    if (lone.length === before) return { web: left, gpui: right, lone };
  }
}

function pairTexts(web: LookText[], gpui: LookText[]) {
  const rest = [...gpui];
  const pairs: [LookText, LookText][] = [];
  const unmatched: LookText[] = [];
  for (const text of web) {
    const at = rest.findIndex((other) => other.text === text.text);
    if (at < 0) unmatched.push(text);
    else pairs.push([text, rest.splice(at, 1)[0] as LookText]);
  }
  // What is left pairs by order, so a wrong string is one finding and not two missing texts.
  while (unmatched.length > 0 && rest.length > 0) {
    pairs.push([unmatched.shift() as LookText, rest.shift() as LookText]);
  }
  return { pairs, webOnly: unmatched, gpuiOnly: rest };
}

function texts(out: Finding[], state: string, web: LookNode, gpui: LookNode): void {
  const found = pairTexts(web.texts, gpui.texts);
  for (const text of found.webOnly) putter(out, state, web, text.text)('text', 'yes', 'no');
  for (const text of found.gpuiOnly) putter(out, state, gpui, text.text)('text', 'no', 'yes');
  for (const [a, b] of found.pairs) {
    const put = putter(out, state, web, a.text);
    put('text string', a.text, b.text);
    put('text left', a.x - web.box.x, b.x - gpui.box.x);
    put('text right', a.right - web.box.x, b.right - gpui.box.x);
    put('text centre y', a.cy - web.box.y, b.cy - gpui.box.y);
    put('text size', a.size, b.size, 0);
    put('text weight', a.weight, b.weight, 0);
    put('text family', a.family, b.family);
    put('text colour', a.colour, b.colour);
  }
}

function own(out: Finding[], state: string, web: LookNode, gpui: LookNode): void {
  const put = putter(out, state, web);
  put('background', web.background, gpui.background);
  for (const side of SIDES) {
    const [a, b] = [web.borders[side], gpui.borders[side]];
    put(`border ${side} width`, a?.width ?? 0, b?.width ?? 0);
    put(`border ${side} colour`, a?.colour ?? null, b?.colour ?? null);
  }
  web.radius.forEach((corner, i) => {
    put('radius', corner, gpui.radius[i] ?? 0);
  });
  put('opacity', web.opacity, gpui.opacity, 0.01);
  put('ink', web.ink, gpui.ink);
}

/** `parents` are the paired parents, which positions are taken from: a shifted box is one finding,
 * not one per descendant. */
function node(
  out: Finding[],
  state: string,
  web: LookNode,
  gpui: LookNode,
  parents: [LookNode, LookNode],
): void {
  const put = putter(out, state, web);
  const [a, b] = parents;
  put('x', web.box.x - a.box.x, gpui.box.x - b.box.x);
  put('y', web.box.y - a.box.y, gpui.box.y - b.box.y);
  put('w', web.box.w, gpui.box.w);
  put('h', web.box.h, gpui.box.h);
  own(out, state, web, gpui);
  const found = pool(web, gpui);
  for (const { side, node: lone } of found.lone) {
    putter(out, state, lone)(
      'present',
      side === 'web' ? 'yes' : 'no',
      side === 'web' ? 'no' : 'yes',
    );
  }
  texts(out, state, found.web, found.gpui);
  children(out, state, found.web, found.gpui);
}

function children(out: Finding[], state: string, web: LookNode, gpui: LookNode): void {
  const rest = [...gpui.children];
  for (const child of web.children) {
    const at = rest.findIndex((other) => other.testid === child.testid);
    if (at < 0) putter(out, state, child)('present', 'yes', 'no');
    else node(out, state, child, rest.splice(at, 1)[0] as LookNode, [web, gpui]);
  }
  for (const extra of rest) putter(out, state, extra)('present', 'no', 'yes');
}

export function diff(state: string, web: LookNode, gpui: LookNode): Finding[] {
  const out: Finding[] = [];
  node(out, state, web, gpui, [web, gpui]);
  return out;
}
