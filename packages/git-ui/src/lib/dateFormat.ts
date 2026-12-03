/** DOM-bound, so not in git-core. */
import { formatAbsoluteUtc } from '@workbench/behaviour/format';

/** A representative widest sample: the format has fixed length and `.kira-cell-date` uses
 * `tabular-nums`, so any timestamp is as wide. */
const WIDEST_SAMPLE_TIMESTAMP = Date.UTC(2024, 11, 30, 22, 48) / 1000;

let measureCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;

/** Pixel width of the widest `formatAbsoluteUtc` string in `font` (the type scale follows host
 * settings); `0` without a DOM, harmless under CommitGrid.vue's floor. */
export function measureAbsoluteDateWidth(font: string): number {
  if (typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined') return 0;
  if (!measureCanvas) {
    measureCanvas =
      typeof OffscreenCanvas !== 'undefined'
        ? new OffscreenCanvas(1, 1)
        : document.createElement('canvas');
  }
  // The `getContext('2d')` overloads do not unify across `HTMLCanvasElement | OffscreenCanvas`;
  // both return one 2D-context shape, so the cast is sound.
  const ctx = measureCanvas.getContext('2d') as
    | CanvasRenderingContext2D
    | OffscreenCanvasRenderingContext2D
    | null;
  if (!ctx) return 0;
  ctx.font = font;
  return ctx.measureText(formatAbsoluteUtc(WIDEST_SAMPLE_TIMESTAMP)).width;
}
