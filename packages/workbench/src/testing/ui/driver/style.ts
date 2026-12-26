/** The CSS properties a mark can answer, in the computed form a browser gives. */
import type { MarkNode } from './host.ts';
import { textsOf } from './selectors.ts';

const BORDER_WIDTH = /^border-(top|right|bottom|left)-width$/;
const BORDER_COLOR = /^border-(top|right|bottom|left)-color$/;
/** In the order a mark lists its corners. */
const CORNERS = ['top-left', 'top-right', 'bottom-right', 'bottom-left'];
const CORNER_RADIUS = /^border-(top-left|top-right|bottom-right|bottom-left)-radius$/;
const SUPPORTED = [
  'color',
  'background-color',
  'border-color',
  'border-radius',
  'font-family',
  'text-overflow',
  'text-transform',
  'width',
  'height',
  'opacity',
  'font-size',
  'font-weight',
  'text-align',
  'padding-left',
  'line-height',
  '-webkit-line-clamp',
];

export function checkStyleProperty(property: string): void {
  const sided =
    BORDER_WIDTH.test(property) || BORDER_COLOR.test(property) || CORNER_RADIUS.test(property);
  if (!SUPPORTED.includes(property) && !sided) {
    throw new Error(
      `CSS property "${property}" cannot be read from a GPUI mark ` +
        `(only ${SUPPORTED.join(', ')} and border side widths and colours); ` +
        'assert a data-* value, or tag the test @web',
    );
  }
}

function rgb(hex: string | undefined): string {
  if (!hex) return 'rgba(0, 0, 0, 0)';
  const [r, g, b, a] = [1, 3, 5, 7].map((at) =>
    at < hex.length ? Number.parseInt(hex.slice(at, at + 2), 16) : 255,
  );
  return a === 255 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${+(a / 255).toFixed(3)})`;
}

const FONT_KEYS = {
  'font-size': 'size',
  'font-weight': 'weight',
  'font-family': 'family',
} as const;

/** The one size, weight or family the mark's texts are shaped with. */
function fontOf(mark: MarkNode, property: keyof typeof FONT_KEYS): string {
  const key = FONT_KEYS[property];
  const values = new Set(
    textsOf(mark).flatMap(({ font, runs }) => {
      const own = runs?.length ? runs.map((run) => run[key] ?? font?.[key]) : [font?.[key]];
      return own.filter((value) => value !== undefined);
    }),
  );
  if (values.size !== 1) {
    throw new Error(`${property}: the mark "${mark.testid}" draws ${values.size} values, not one`);
  }
  const [value] = values;
  return property === 'font-size' ? `${value}px` : String(value);
}

function alignOf(mark: MarkNode): string {
  const aligns = new Set(textsOf(mark).map((text) => text.align ?? 'left'));
  if (aligns.size !== 1) {
    throw new Error(`text-align: the mark "${mark.testid}" draws ${aligns.size} values, not one`);
  }
  return [...aligns][0] as string;
}

/** A side or corner property; `undefined` for another one. */
function boxStyleOf(mark: MarkNode, property: string): string | undefined {
  const side = BORDER_WIDTH.exec(property)?.[1] as 'top' | 'right' | 'bottom' | 'left' | undefined;
  if (side) return `${mark.borders?.[side]?.width ?? 0}px`;
  const edge = BORDER_COLOR.exec(property)?.[1] as 'top' | 'right' | 'bottom' | 'left' | undefined;
  if (edge) return rgb(mark.borders?.[edge]?.color);
  const corner = CORNER_RADIUS.exec(property)?.[1];
  if (corner) {
    const all = [mark.radius ?? 0].flat();
    return `${all[all.length === 1 ? 0 : CORNERS.indexOf(corner)]}px`;
  }
  return undefined;
}

/** What the mark's text says about itself; `undefined` for another property. */
function textStyleOf(mark: MarkNode, property: string): string | undefined {
  if (property === 'text-overflow') {
    return textsOf(mark).some((text) => text.truncated) ? 'ellipsis' : 'clip';
  }
  if (property === 'text-align') return alignOf(mark);
  if (property === 'text-transform') {
    const capped = textsOf(mark).some((text) => text.shown !== undefined);
    return capped ? 'uppercase' : 'none';
  }
  return undefined;
}

export function styleOf(mark: MarkNode, property: string): string {
  checkStyleProperty(property);
  if (property === 'opacity') return String(mark.opacity ?? 1);
  const box = boxStyleOf(mark, property);
  if (box !== undefined) return box;
  if (property === 'width') return `${mark.box.w}px`;
  if (property === 'height') return `${mark.box.h}px`;
  if (property === 'border-radius') {
    // One value, or the four corners as a browser lists them.
    return [mark.radius ?? 0]
      .flat()
      .map((corner) => `${corner}px`)
      .join(' ');
  }
  if (property in FONT_KEYS) return fontOf(mark, property as keyof typeof FONT_KEYS);
  const typed = textStyleOf(mark, property);
  if (typed !== undefined) return typed;
  if (property === 'padding-left') {
    // The app states it from the element's own style; a mark without it cannot answer.
    const stated = mark.attrs?.['data-padding-left'];
    if (stated === undefined) {
      throw new Error(`padding-left: the mark "${mark.testid}" does not state its padding`);
    }
    return stated;
  }
  if (property === 'line-height') {
    const stated = mark.attrs?.['data-line-height'];
    if (stated !== undefined) return stated;
    const heights = new Set(textsOf(mark).map((text) => text.box.h));
    if (heights.size !== 1) {
      throw new Error(
        `line-height: the mark "${mark.testid}" draws ${heights.size} values, not one`,
      );
    }
    return `${[...heights][0]}px`;
  }
  if (property === '-webkit-line-clamp') {
    const stated = mark.attrs?.['data-line-clamp'];
    if (stated === undefined) {
      throw new Error(`-webkit-line-clamp: the mark "${mark.testid}" does not state its clamp`);
    }
    return stated;
  }
  if (property === 'background-color') return rgb(mark.background);
  if (property === 'border-color') return rgb(mark.border);
  const colours = new Set(textsOf(mark).flatMap((text) => text.runs?.map((r) => r.color) ?? []));
  if (colours.size === 0 && mark.ink) return rgb(mark.ink);
  if (colours.size !== 1) {
    throw new Error(`color: the mark "${mark.testid}" draws ${colours.size} text colours, not one`);
  }
  return rgb([...colours][0]);
}
