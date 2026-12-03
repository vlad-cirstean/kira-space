// Band and selection classes, a leaf of colour.ts (re-exported) so cva recipes skip its i18n and
// domain imports. Literal strings: Tailwind emits only scanned classes.
export const BAND = 'bg-(--band)';
export const BAND_INTERACTIVE = 'bg-(--band) hover:bg-(--band-hover)';
export const BAND_ACTIVE = 'bg-(--band-hover)';

/** Selected branch row in a card: field ground and a 1px inset ring. */
export const SELECTION_ROW = 'bg-field [--row-ground:var(--color-field)] ring-1 ring-inset ring-fg';
/** Checked swatch ring. */
export const SWATCH_RING = 'data-[state=checked]:outline-2 outline-offset-2 outline-fg';
