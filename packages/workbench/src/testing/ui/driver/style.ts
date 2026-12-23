/** The CSS properties a mark can answer, in the computed form a browser gives. */
import type { MarkNode } from './host.ts';
import { textsOf } from './selectors.ts';

const SUPPORTED = [
  'color',
  'background-color',
  'border-color',
  'border-top-color',
  'border-right-color',
  'border-bottom-color',
  'border-left-color',
  'width',
  'height',
];

export function checkStyleProperty(property: string): void {
  if (!SUPPORTED.includes(property)) {
    throw new Error(
      `CSS property "${property}" cannot be read from a GPUI mark (only ${SUPPORTED.join(', ')}); ` +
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
  if (property === 'width') return `${mark.box.w}px`;
  if (property === 'height') return `${mark.box.h}px`;
  if (property === 'background-color') return rgb(mark.background);
  if (property.startsWith('border')) return rgb(mark.border);
  const colours = new Set(textsOf(mark).flatMap((text) => text.runs?.map((r) => r.color) ?? []));
  if (colours.size !== 1) {
    throw new Error(`color: the mark "${mark.testid}" draws ${colours.size} text colours, not one`);
  }
  return rgb([...colours][0]);
}
