import { z } from 'zod';

export const paletteColorSchema = /*#__PURE__*/ z.enum([
  'none',
  'red',
  'orange',
  'amber',
  'olive',
  'lime',
  'green',
  'teal',
  'cyan',
  'sky',
  'blue',
  'indigo',
  'violet',
  'magenta',
  'grey',
]); // names resolve through packages/theme/src/colour.ts (olive, cyan, indigo display as lime, sky, blue).
// 'none' is a real stored value (no colour; the rail slot stays reserved) rather than a nullable field, so adding it needs no DB or schema change.
export type PaletteColor = z.infer<typeof paletteColorSchema>;

/** The offered subset, not the storable one: paletteColorSchema stays whole so a row with a retired colour keeps parsing and painting.
 *  Picker order: chromatic hues by angle, grey last; paint lives in packages/theme/src/colour.ts. */
export const PALETTE_COLOR_CHOICES = [
  'none',
  'red',
  'orange',
  'amber',
  'lime',
  'green',
  'teal',
  'sky',
  'blue',
  'violet',
  'magenta',
  'grey',
] as const satisfies readonly PaletteColor[];

/** One of the offered palette colours (`none` included). */
export type OfferedColor = (typeof PALETTE_COLOR_CHOICES)[number];
