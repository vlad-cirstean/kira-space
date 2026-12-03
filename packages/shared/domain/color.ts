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
]);
// 'none' is a real stored value (the rail slot stays reserved), so adding it needs no schema
// change.
export type PaletteColor = z.infer<typeof paletteColorSchema>;

/**
 * The offered subset, not the storable one: paletteColorSchema stays whole so a retired colour
 * keeps parsing.
 */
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
