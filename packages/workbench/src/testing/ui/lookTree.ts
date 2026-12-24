/** The DOM of a region in the shape `kira-testhost` reports its marks, for the look compare. */
import type { Locator } from '@playwright/test';
import type { MarkNode, TextNode } from './driver/host.ts';

/** A part web marks with a class only: its selector and the test id the GPUI mark has. */
export interface LookPart {
  readonly web: string;
  readonly mark: string;
}

export interface WebTree {
  /** The colour behind the region, which alpha colours blend over. */
  base: string;
  tree: MarkNode;
  /** Elements that paint something the tree cannot say: `tag.class (what)`, one per element. */
  unnamed: string[];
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

  const iconOf = (el: Element): string | undefined => {
    const glyph = el.classList.contains('codicon')
      ? /^codicon-(?!.*-mod)(.+)/
      : el.classList.contains('lucide')
        ? /^lucide-(.+?)(?:-icon)?$/
        : null;
    if (!glyph) return undefined;
    const name = [...el.classList].find((c) => glyph.test(c));
    return name && glyph.exec(name)?.[1];
  };

  const testidOf = (el: Element): { testid: string; icon?: string } | null => {
    const icon = iconOf(el);
    const given = el.getAttribute('data-testid');
    if (given) return { testid: given, icon };
    if (el.classList.contains('codicon')) return { testid: 'icon', icon };
    const part = parts.find((p) => el.matches(p.web));
    return part ? { testid: part.mark, icon } : null;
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
    if (
      node.testid === 'icon' ||
      node.testid === 'lucide-icon' ||
      node.attrs?.['data-icon'] !== undefined
    )
      node.ink = hex(style.color, alpha);
  };

  const unnamed: string[] = [];
  /** What `el` paints that no dump value states. */
  const extras = (el: Element): string[] => {
    const style = getComputedStyle(el);
    const found: string[] = [];
    if (style.boxShadow !== 'none') found.push('shadow');
    if (style.outlineStyle !== 'none' && Number.parseFloat(style.outlineWidth) > 0)
      found.push('outline');
    if (style.backgroundImage.includes('gradient')) found.push('gradient');
    for (const pseudo of ['::before', '::after']) {
      const set = getComputedStyle(el, pseudo);
      if (set.content === 'none' || set.content === 'normal') continue;
      if (hex(set.backgroundColor, 1) || Number.parseFloat(set.borderTopWidth) > 0)
        found.push(pseudo);
    }
    return found;
  };
  const note = (el: Element, what: string[]): void => {
    if (what.length === 0) return;
    const classes = [...el.classList].slice(0, 3).join('.');
    unnamed.push(`${el.tagName.toLowerCase()}${classes ? `.${classes}` : ''} (${what.join(', ')})`);
  };
  /** The fill of an element that is no mark, which what it holds blends over. */
  const veiled = (el: Element, alpha: number, veil: string[]): string[] => {
    const style = getComputedStyle(el);
    if (style.visibility === 'hidden') return veil;
    const background = hex(style.backgroundColor, alpha);
    const bordered = ['top', 'right', 'bottom', 'left'].some(
      (side) =>
        Number.parseFloat(style.getPropertyValue(`border-${side}-width`)) > 0 &&
        style.getPropertyValue(`border-${side}-style`) !== 'none' &&
        hex(style.getPropertyValue(`border-${side}-color`), alpha),
    );
    note(el, [
      ...(background ? ['background'] : []),
      ...(bordered ? ['border'] : []),
      ...extras(el),
    ]);
    return background ? [...veil, background] : veil;
  };

  interface Piece {
    node: Text;
    color: string;
    size: number;
    weight: number;
    family: string;
    transform: string;
  }

  const familyOf = (style: CSSStyleDeclaration): string =>
    (style.fontFamily.split(',')[0] ?? '').trim().replace(/^["']|["']$/g, '');
  const pieceOf = (node: Text, style: CSSStyleDeclaration): Piece => ({
    node,
    color: style.color,
    size: round(Number.parseFloat(style.fontSize)),
    weight: Number(style.fontWeight),
    family: familyOf(style),
    transform: style.textTransform,
  });

  const shown = (data: string, transform: string): string => {
    if (transform === 'uppercase') return data.toUpperCase();
    if (transform === 'lowercase') return data.toLowerCase();
    if (transform !== 'capitalize') return data;
    return data.replace(/(^|[\s([{/-])(\p{L})/gu, (_, lead, letter) => lead + letter.toUpperCase());
  };

  /** The nearest ancestor that is not a plain inline span: what one GPUI text stands for. */
  const blockOf = (start: Element, stop: Element): Element => {
    let el = start;
    while (el !== stop && el.parentElement && getComputedStyle(el).display === 'inline') {
      el = el.parentElement;
    }
    return el;
  };

  /** The string the pieces show and how each stretch of it is set, as CSS white space collapses
   * it. */
  const joined = (pieces: Piece[], keep: boolean, alpha: number) => {
    let text = '';
    const runs: NonNullable<TextNode['runs']> = [];
    for (const piece of pieces) {
      let data = shown(piece.node.data, piece.transform);
      if (!keep) {
        data = data.replace(/\s+/g, ' ');
        if (text === '' || text.endsWith(' ')) data = data.replace(/^ /, '');
      }
      if (data === '') continue;
      const color = hex(piece.color, alpha) ?? `#${'0'.repeat(8)}`;
      const { size, weight, family } = piece;
      const last = runs.at(-1);
      if (
        last?.color === color &&
        last.size === size &&
        last.weight === weight &&
        last.family === family
      )
        last.end += data.length;
      else
        runs.push({
          start: text.length,
          end: text.length + data.length,
          color,
          size,
          weight,
          family,
        });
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

  const textOf = (
    block: Element,
    pieces: Piece[],
    clip: Rect | null,
    alpha: number,
  ): TextNode | null => {
    const style = getComputedStyle(block);
    const first = pieces.find((p) => p.node.data.trim() !== '');
    const glyphs = glyphBounds(pieces);
    if (!first || !glyphs) return null;
    const keep = style.whiteSpace.startsWith('pre') || style.whiteSpace === 'break-spaces';
    const { text, runs } = joined(pieces, keep, alpha);
    if (text === '') return null;
    // What an ellipsis cuts off is not painted: it ends at the content edge.
    const right = glyphs.x + glyphs.w;
    const edge =
      block.getBoundingClientRect().right -
      (Number.parseFloat(style.borderRightWidth) || 0) -
      (Number.parseFloat(style.paddingRight) || 0);
    const truncated = style.textOverflow === 'ellipsis' && right > edge + 0.5;
    const cutAt = truncated ? edge : right;
    const box = rect(glyphs.x, glyphs.y, cutAt, glyphs.y + glyphs.h);
    return {
      text,
      box,
      clip: clip ? cut(box, clip) : null,
      truncated,
      runs,
      font: { size: first.size, weight: first.weight, family: first.family },
      ink: { x: box.x, w: box.w },
    };
  };

  /** What a form control shows, and the colour it shows it in. */
  const heldBy = (
    el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement,
    style: CSSStyleDeclaration,
  ): { value: string; colour: string } => {
    const colour = style.color;
    if (el instanceof HTMLSelectElement)
      return { value: el.selectedOptions[0]?.text ?? '', colour };
    if (/^(checkbox|radio|range|file|hidden|color|image)$/.test(el.type))
      return { value: '', colour };
    if (el.value === '')
      return { value: el.placeholder, colour: getComputedStyle(el, '::placeholder').color };
    return { value: el.type === 'password' ? '\u2022'.repeat(el.value.length) : el.value, colour };
  };

  /** How far the text of a control starts into its content box. */
  const alignShift = (align: string, spare: number): number => {
    if (spare <= 0) return 0;
    if (align === 'center') return spare / 2;
    return align === 'right' || align === 'end' ? spare : 0;
  };

  /** What an input, a textarea or a select shows: the DOM holds it as no text node. */
  const fieldText = (el: Element, clip: Rect | null, alpha: number): TextNode | null => {
    if (
      !(el instanceof HTMLInputElement) &&
      !(el instanceof HTMLTextAreaElement) &&
      !(el instanceof HTMLSelectElement)
    )
      return null;
    const style = getComputedStyle(el);
    const outer = el.getBoundingClientRect();
    if (style.visibility === 'hidden' || outer.width <= 1 || outer.height <= 1) return null;
    const held = heldBy(el, style);
    const value = shown(held.value, style.textTransform);
    if (value === '' || !canvas) return null;
    const px = (v: string) => Number.parseFloat(v) || 0;
    const left = outer.left + px(style.borderLeftWidth) + px(style.paddingLeft);
    const right = outer.right - px(style.borderRightWidth) - px(style.paddingRight);
    const top = outer.top + px(style.borderTopWidth) + px(style.paddingTop);
    const bottom = outer.bottom - px(style.borderBottomWidth) - px(style.paddingBottom);
    const multiline = el instanceof HTMLTextAreaElement;
    const lines = multiline ? value.split('\n') : [value];
    canvas.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const width = Math.max(...lines.map((line) => canvas.measureText(line).width));
    const x = left + alignShift(style.textAlign, right - left - width) - el.scrollLeft;
    const line = px(style.lineHeight) || px(style.fontSize) * 1.2;
    const y = multiline ? top - el.scrollTop : top;
    const height = multiline ? line * lines.length : bottom - top;
    const box = rect(Math.max(x, left), y, Math.min(x + width, right), y + height);
    const color = hex(held.colour, alpha) ?? `#${'0'.repeat(8)}`;
    return {
      text: value,
      box,
      clip: clip ? cut(box, clip) : null,
      truncated: x + width > right + 0.5,
      runs: [{ start: 0, end: value.length, color }],
      font: {
        size: round(px(style.fontSize)),
        weight: Number(style.fontWeight),
        family: familyOf(style),
      },
      ink: { x: box.x, w: box.w },
      field: true,
    };
  };

  const attrsOf = (el: Element, icon: string | undefined): Record<string, string> => {
    const attrs: Record<string, string> = {};
    for (const attr of el.attributes) {
      if (attr.name.startsWith('data-') && !/^data-(testid|look-mask)$/.test(attr.name))
        attrs[attr.name] = attr.value;
    }
    if (icon) attrs['data-icon'] = icon;
    return attrs;
  };

  interface Group {
    pieces: Piece[];
    clip: Rect | null;
    alpha: number;
    veil: string[];
  }

  /** What a mark holds, in document order: its child marks, its fields and one entry per block of
   * text. */
  interface Held {
    groups: Map<Element, Group>;
    order: (Element | MarkNode | TextNode)[];
  }

  const clipOf = (parent: Element, within: Rect | null): Rect | null => {
    const set = getComputedStyle(parent);
    if (parent === document.body || !/hidden|auto|scroll|clip/.test(set.overflowX + set.overflowY))
      return within;
    return within && cut(rectOf(parent.getBoundingClientRect()), within);
  };

  const addText = (held: Held, child: Text, parent: Element, stop: Element, at: Group): void => {
    const set = getComputedStyle(parent);
    if (set.visibility === 'hidden') return;
    const block = blockOf(parent, stop);
    const outer = block.getBoundingClientRect();
    // Screen-reader-only text is a one pixel box.
    if (outer.width <= 1 || outer.height <= 1) return;
    let group = held.groups.get(block);
    if (!group) {
      group = { ...at, pieces: [] };
      held.groups.set(block, group);
      held.order.push(block);
    }
    group.pieces.push(pieceOf(child, set));
  };

  const addElement = (held: Held, child: Element, stop: Element, at: Group): void => {
    const next = getComputedStyle(child);
    if (next.display === 'none') return;
    const alpha = at.alpha * Number(next.opacity);
    // What is faded out entirely is not drawn.
    if (alpha <= 0.01) return;
    const found = testidOf(child);
    if (found && next.display !== 'contents') {
      const built = mark(child, found, at.clip, at.alpha, at.veil);
      // A hidden mark draws nothing, unless a child opts back in.
      if (next.visibility !== 'hidden' || built.children?.length) held.order.push(built);
      return;
    }
    if (child.hasAttribute('data-look-mask')) return;
    const veil = next.display === 'contents' ? at.veil : veiled(child, alpha, at.veil);
    const field = fieldText(child, at.clip, alpha);
    if (field) held.order.push(veil.length > 0 ? { ...field, veil } : field);
    visit(held, child, stop, { ...at, alpha, veil });
  };

  /** `at` is how `parent` is seen: clip, alpha and the fills since the mark. */
  const visit = (held: Held, parent: Element, stop: Element, at: Group): void => {
    // A field's text nodes are its first value, not what it shows.
    if (parent instanceof HTMLTextAreaElement || parent instanceof HTMLSelectElement) return;
    const inner = { ...at, clip: clipOf(parent, at.clip) };
    for (const child of parent.childNodes) {
      if (child instanceof Text) addText(held, child, parent, stop, inner);
      else if (child instanceof Element) addElement(held, child, stop, inner);
    }
  };

  const textsOf = ({ groups, order }: Held): (MarkNode | TextNode)[] =>
    order.flatMap((item) => {
      if (!(item instanceof Element)) return [item];
      const group = groups.get(item);
      const text = group && textOf(item, group.pieces, group.clip, group.alpha);
      if (!group || !text) return [];
      return [group.veil.length > 0 ? { ...text, veil: group.veil } : text];
    });

  const mark = (
    el: Element,
    id: { testid?: string; icon?: string },
    clip: Rect | null,
    alpha: number,
    veil: string[],
  ): MarkNode => {
    const box = rectOf(el.getBoundingClientRect());
    const style = getComputedStyle(el);
    const own = alpha * Number(style.opacity);
    const node: MarkNode = {
      n: count++,
      testid: id.testid,
      attrs: attrsOf(el, id.icon),
      box,
      clip: clip ? cut(box, clip) : null,
      children: [],
    };
    if (veil.length > 0) node.veil = veil;
    if (own < 1) node.opacity = round(own);
    if (el.hasAttribute('data-look-mask')) {
      node.masked = true;
      return node;
    }
    if (style.visibility !== 'hidden') {
      paint(node, el, own);
      note(el, extras(el));
    }
    const held: Held = { groups: new Map(), order: [] };
    visit(held, el, el, { pieces: [], clip, alpha: own, veil: [] });
    node.children = textsOf(held);
    const field = fieldText(el, clip, own);
    if (field) node.children.push(field);
    return node;
  };

  let base = `#${'0'.repeat(6)}`;
  for (let el: Element | null = root.parentElement; el; el = el.parentElement) {
    const found = hex(getComputedStyle(el).backgroundColor, 1);
    if (found && found.length === 7) {
      base = found;
      break;
    }
  }
  const tree = mark(root, testidOf(root) ?? {}, viewport, 1, []);
  return { base, tree, unnamed };
}

export const webTree = (region: Locator, parts: readonly LookPart[]): Promise<WebTree> =>
  region.evaluate(walk, parts as LookPart[]);
