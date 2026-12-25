// Band and selection classes, split from colour.ts (re-exported) so cva recipes skip its i18n
// imports; literal strings for Tailwind's scan.
export const BAND = 'bg-(--band)';
export const BAND_INTERACTIVE = 'bg-(--band) hover:bg-(--band-hover)';
export const BAND_ACTIVE = 'bg-(--band-hover)';

/** Checked swatch ring. */
export const SWATCH_RING = 'data-[state=checked]:outline-2 outline-offset-2 outline-fg';
