// Band and selection class strings, a leaf of colour.ts (re-exported there) so class-variance
// recipes can use them without pulling the i18n and shared-domain imports of the colour module.
// Literal strings: Tailwind emits only scanned classes.
export const BAND = 'bg-(--band)';
export const BAND_INTERACTIVE = 'bg-(--band) hover:bg-(--band-hover)';
export const BAND_ACTIVE = 'bg-(--band-hover)';

/** Selected card or span row: 1.5px neutral outline inside the border, so no reflow. */
export const SELECTION_RING = 'outline-[1.5px] outline-solid -outline-offset-[1.5px] outline-fg';
/** Selected branch row in a card: field ground and a 1px inset ring. */
export const SELECTION_ROW = 'bg-field [--row-ground:var(--color-field)] ring-1 ring-inset ring-fg';
/** Checked swatch ring. */
export const SWATCH_RING = 'data-[state=checked]:outline-2 outline-offset-2 outline-fg';
