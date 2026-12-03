/** Canvas measurement for the commit grid's absolute date column. DOM-bound, so not in git-core. */
import { formatAbsoluteUtc } from '@workbench/behaviour/format';

/** A representative widest sample: the format never varies in length and `.kira-cell-date` uses `tabular-nums`, so
 *  any concrete timestamp is as wide as any other. `Date.UTC` keeps it legible. */
const WIDEST_SAMPLE_TIMESTAMP = Date.UTC(2024, 11, 30, 22, 48) / 1000;

let measureCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;

/** Pixel width of the widest `formatAbsoluteUtc` string in `font` (a CSS font shorthand read from a live
 *  `.kira-cell-date` probe). The type scale follows host settings, so measure rather than hard-code. Returns `0`
 *  without a DOM (bun:test); `CommitGrid.vue`'s `Math.max(152, ...)` floor makes that harmless. */
export function measureAbsoluteDateWidth(font: string): number {
  if (typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined') return 0;
  if (!measureCanvas) {
    measureCanvas =
      typeof OffscreenCanvas !== 'undefined'
        ? new OffscreenCanvas(1, 1)
        : document.createElement('canvas');
  }
  // `HTMLCanvasElement | OffscreenCanvas` `getContext('2d')` overloads do not unify across the union; both return the
  // same 2D-context shape, so the cast asserts a real shared interface.
  const ctx = measureCanvas.getContext('2d') as
    | CanvasRenderingContext2D
    | OffscreenCanvasRenderingContext2D
    | null;
  if (!ctx) return 0;
  ctx.font = font;
  return ctx.measureText(formatAbsoluteUtc(WIDEST_SAMPLE_TIMESTAMP)).width;
}
