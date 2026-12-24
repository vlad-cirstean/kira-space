/** The CSS properties a mark can answer, in the computed form a browser gives. */
import type { MarkNode } from './host.ts';
import { textsOf } from './selectors.ts';

const BORDER_WIDTH = /^border-(top|right|bottom|left)-width$/;
const BORDER_COLOR = /^border-(top|right|bottom|left)-color$/;
const SUPPORTED = [
  'color',
  'background-color',
  'border-color',
  'border-radius',
  'width',
  'height',
  'opacity',
];

export function checkStyleProperty(property: string): void {
  const sided = BORDER_WIDTH.test(property) || BORDER_COLOR.test(property);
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

export function styleOf(mark: MarkNode, property: string): string {
  checkStyleProperty(property);
  if (property === 'opacity') return String(mark.opacity ?? 1);
  const side = BORDER_WIDTH.exec(property)?.[1] as 'top' | 'right' | 'bottom' | 'left' | undefined;
  if (side) return `${mark.borders?.[side]?.width ?? 0}px`;
  const edge = BORDER_COLOR.exec(property)?.[1] as 'top' | 'right' | 'bottom' | 'left' | undefined;
  if (edge) return rgb(mark.borders?.[edge]?.color);
  if (property === 'width') return `${mark.box.w}px`;
  if (property === 'height') return `${mark.box.h}px`;
  if (property === 'border-radius') {
    // One value, or the four corners as a browser lists them.
    return [mark.radius ?? 0]
      .flat()
      .map((corner) => `${corner}px`)
      .join(' ');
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
