/** The DOM of a region in the shape `kira-testhost` reports its marks, for the look compare. */
import type { Locator } from '@playwright/test';
import type { MarkNode } from './driver/host.ts';

/** A part web marks with a class only: its selector and the test id the GPUI mark has. */
export interface LookPart {
  readonly web: string;
  readonly mark: string;
}

export interface WebTree {
  /** The colour behind the region, which alpha colours blend over. */
  base: string;
  tree: MarkNode;
}

// Runs in the page: it may use nothing from this module.
function walk(root: Element, parts: readonly LookPart[]): WebTree {
  type Rect = { x: number; y: number; w: number; h: number };
  type Rgba = [number, number, number, number];
  const round = (v: number) => Math.round(v * 100) / 100;
  const rect = (l: number, t: number, r: number, b: number): Rect => ({
    x: round(l),
    y: round(t),
    w: round(Math.max(0, r - l)),
    h: round(Math.max(0, b - t)),
  });
  const rectOf = (r: DOMRect): Rect => rect(r.left, r.top, r.right, r.bottom);
  const cut = (a: Rect, b: Rect): Rect | null => {
    const l = Math.max(a.x, b.x);
    const t = Math.max(a.y, b.y);
    const r = Math.min(a.x + a.w, b.x + b.w);
    const d = Math.min(a.y + a.h, b.y + b.h);
    return r > l && d > t ? rect(l, t, r, d) : null;
  };

  const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const cache = new Map<string, Rgba>();
  const parse = (css: string): Rgba => {
    let found = cache.get(css);
    if (found) return found;
    const plain = css.match(/^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)(?:, ([\d.]+))?\)$/);
    const srgb = css.match(/^color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.]+))?\)$/);
    if (plain) {
      found = [Number(plain[1]), Number(plain[2]), Number(plain[3]), Number(plain[4] ?? 1)];
    } else if (srgb) {
      const byte = (v: string | undefined) => Math.round(Number(v) * 255);
      found = [byte(srgb[1]), byte(srgb[2]), byte(srgb[3]), Number(srgb[4] ?? 1)];
    } else if (canvas) {
      canvas.clearRect(0, 0, 1, 1);
      canvas.fillStyle = css;
      canvas.fillRect(0, 0, 1, 1);
      const [r = 0, g = 0, b = 0, a = 0] = canvas.getImageData(0, 0, 1, 1).data;
      found = [r, g, b, a / 255];
    } else found = [0, 0, 0, 0];
    cache.set(css, found);
    return found;
  };
  const hex = (css: string, alpha: number): string | undefined => {
    const [r, g, b, a] = parse(css);
    const out = a * alpha;
    if (out <= 0) return undefined;
    const pair = (v: number) => Math.round(v).toString(16).padStart(2, '0');
    return `#${pair(r)}${pair(g)}${pair(b)}${out < 1 ? pair(out * 255) : ''}`;
  };

  const testidOf = (el: Element): { testid: string; icon?: string } | null => {
    const given = el.getAttribute('data-testid');
    if (given) return { testid: given };
    if (el.classList.contains('codicon')) {
      const glyph = /^codicon-(?!.*-mod)(.+)/;
      const name = [...el.classList].find((c) => glyph.test(c));
      return { testid: 'icon', icon: name && glyph.exec(name)?.[1] };
    }
    const part = parts.find((p) => el.matches(p.web));
    return part ? { testid: part.mark } : null;
  };

  let count = 0;
  const viewport = rect(0, 0, window.innerWidth, window.innerHeight);

  const radiusOf = (style: CSSStyleDeclaration, box: Rect): number | number[] | undefined => {
    const most = Math.min(box.w, box.h) / 2;
    const corners = [
      style.borderTopLeftRadius,
      style.borderTopRightRadius,
      style.borderBottomRightRadius,
      style.borderBottomLeftRadius,
    ].map((v) => round(Math.min(Number.parseFloat(v) || 0, most)));
    if (corners.every((c) => c <= 0)) return undefined;
    return corners.every((c) => c === corners[0]) ? corners[0] : corners;
  };

  const paint = (node: MarkNode, el: Element, alpha: number): void => {
    const style = getComputedStyle(el);
    const background = hex(style.backgroundColor, alpha);
    if (background) node.background = background;
    const borders: NonNullable<MarkNode['borders']> = {};
    for (const side of ['top', 'right', 'bottom', 'left'] as const) {
      const width = Number.parseFloat(style.getPropertyValue(`border-${side}-width`)) || 0;
      if (width <= 0 || style.getPropertyValue(`border-${side}-style`) === 'none') continue;
      const color = hex(style.getPropertyValue(`border-${side}-color`), alpha);
      if (color) borders[side] = { width: round(width), color };
    }
    if (Object.keys(borders).length > 0) node.borders = borders;
    if (background || node.borders) {
      const radius = radiusOf(style, node.box);
      if (radius !== undefined) node.radius = radius;
    }
    if (node.testid === 'icon' || node.testid === 'lucide-icon') node.ink = hex(style.color, alpha);
  };

  interface Piece {
    node: Text;
    color: string;
  }

  /** The nearest ancestor that is not a plain inline span: what one GPUI text stands for. */
  const blockOf = (start: Element, stop: Element): Element => {
    let el = start;
    while (el !== stop && el.parentElement && getComputedStyle(el).display === 'inline') {
      el = el.parentElement;
    }
    return el;
  };

  /** The string the pieces show and the colour of each stretch of it, as CSS white space
   * collapses it. */
  const joined = (pieces: Piece[], keep: boolean, alpha: number) => {
    let text = '';
    const runs: { start: number; end: number; color: string }[] = [];
    for (const piece of pieces) {
      let data = piece.node.data;
      if (!keep) {
        data = data.replace(/\s+/g, ' ');
        if (text === '' || text.endsWith(' ')) data = data.replace(/^ /, '');
      }
      if (data === '') continue;
      const color = hex(piece.color, alpha) ?? `#${'0'.repeat(8)}`;
      const last = runs.at(-1);
      if (last?.color === color) last.end += data.length;
      else runs.push({ start: text.length, end: text.length + data.length, color });
      text += data;
    }
    if (!keep) text = text.replace(/ $/, '');
    return { text, runs: runs.map((run) => ({ ...run, end: Math.min(run.end, text.length) })) };
  };

  const glyphBounds = (pieces: Piece[]): Rect | null => {
    const found = pieces
      .filter((piece) => piece.node.data.trim() !== '')
      .flatMap((piece) => {
        const range = document.createRange();
        range.selectNodeContents(piece.node);
        return [...range.getClientRects()].filter((r) => r.width > 0);
      });
    if (found.length === 0) return null;
    return rect(
      Math.min(...found.map((r) => r.left)),
      Math.min(...found.map((r) => r.top)),
      Math.max(...found.map((r) => r.right)),
      Math.max(...found.map((r) => r.bottom)),
    );
  };

  const textOf = (block: Element, pieces: Piece[], clip: Rect | null, alpha: number) => {
    const style = getComputedStyle(block);
    const first = pieces.find((p) => p.node.data.trim() !== '');
    const glyphs = glyphBounds(pieces);
    if (!first || !glyphs) return null;
    const keep = style.whiteSpace.startsWith('pre') || style.whiteSpace === 'break-spaces';
    const { text, runs } = joined(pieces, keep, alpha);
    if (text === '') return null;
    // What an ellipsis cuts off is not painted.
    const right = glyphs.x + glyphs.w;
    const edge = block.getBoundingClientRect().right;
    const cutAt = style.textOverflow === 'ellipsis' ? Math.min(right, edge) : right;
    const box = rect(glyphs.x, glyphs.y, cutAt, glyphs.y + glyphs.h);
    const set = getComputedStyle(first.node.parentElement ?? block);
    return {
      text,
      box,
      clip: clip ? cut(box, clip) : null,
      truncated: cutAt < right,
      runs,
      font: {
        size: round(Number.parseFloat(set.fontSize)),
        weight: Number(set.fontWeight),
        family: (set.fontFamily.split(',')[0] ?? '').trim().replace(/^["']|["']$/g, ''),
      },
      ink: { x: box.x, w: box.w },
    };
  };

  const mark = (
    el: Element,
    id: { testid?: string; icon?: string },
    clip: Rect | null,
    alpha: number,
  ): MarkNode => {
    const box = rectOf(el.getBoundingClientRect());
    const style = getComputedStyle(el);
    const own = alpha * Number(style.opacity);
    const attrs: Record<string, string> = {};
    for (const attr of el.attributes) {
      if (attr.name.startsWith('data-') && attr.name !== 'data-testid')
        attrs[attr.name] = attr.value;
    }
    if (id.icon) attrs['data-icon'] = id.icon;
    const node: MarkNode = {
      n: count++,
      testid: id.testid,
      attrs,
      box,
      clip: clip ? cut(box, clip) : null,
    };
    if (own < 1) node.opacity = round(own);
    if (style.visibility !== 'hidden') paint(node, el, own);
    node.children = [];

    // Texts of this mark, one group per block, in document order.
    const groups = new Map<Element, { pieces: Piece[]; clip: Rect | null; alpha: number }>();
    const order: (Element | MarkNode)[] = [];
    const addText = (child: Text, parent: Element, within: Rect | null, faded: number): void => {
      const set = getComputedStyle(parent);
      if (set.visibility === 'hidden') return;
      const block = blockOf(parent, el);
      const outer = block.getBoundingClientRect();
      // Screen-reader-only text is a one pixel box.
      if (outer.width <= 1 || outer.height <= 1) return;
      let group = groups.get(block);
      if (!group) {
        group = { pieces: [], clip: within, alpha: faded };
        groups.set(block, group);
        order.push(block);
      }
      group.pieces.push({ node: child, color: set.color });
    };
    const clipOf = (parent: Element, within: Rect | null): Rect | null => {
      const set = getComputedStyle(parent);
      if (
        parent === document.body ||
        !/hidden|auto|scroll|clip/.test(set.overflowX + set.overflowY)
      )
        return within;
      return within && cut(rectOf(parent.getBoundingClientRect()), within);
    };
    const visit = (parent: Element, within: Rect | null, faded: number): void => {
      const inner = clipOf(parent, within);
      for (const child of parent.childNodes) {
        if (child instanceof Text) addText(child, parent, inner, faded);
        if (!(child instanceof Element)) continue;
        const next = getComputedStyle(child);
        if (next.display === 'none') continue;
        const found = testidOf(child);
        if (found && next.display !== 'contents') order.push(mark(child, found, inner, faded));
        else visit(child, inner, faded * Number(next.opacity));
      }
    };
    visit(el, clip, own);
    for (const item of order) {
      if (!(item instanceof Element)) {
        node.children.push(item);
        continue;
      }
      const group = groups.get(item);
      if (!group) continue;
      const text = textOf(item, group.pieces, group.clip, group.alpha);
      if (text) node.children.push(text);
    }
    return node;
  };

  let base = `#${'0'.repeat(6)}`;
  for (let el: Element | null = root; el; el = el.parentElement) {
    const found = hex(getComputedStyle(el).backgroundColor, 1);
    if (found && found.length === 7) {
      base = found;
      break;
    }
  }
  const tree = mark(root, testidOf(root) ?? {}, viewport, 1);
  return { base, tree };
}

export const webTree = (region: Locator, parts: readonly LookPart[]): Promise<WebTree> =>
  region.evaluate(walk, parts as LookPart[]);
