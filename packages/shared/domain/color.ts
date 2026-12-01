// The palette Studio's connection colours and an environment's colour both draw from — one palette
// *by construction*, not two lists that happen to match. domain/connection.ts keeps
// connectionColorSchema/ConnectionColor/CONNECTION_COLOR_CHOICES as re-exported aliases of the
// names here, with its existing comments intact — zero call-site churn in Studio,
// an honest name for the shared thing.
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
]); // names resolve through packages/theme/src/colour.ts (olive, cyan, indigo display as lime, sky,
// blue). 'none' is a real, stored value (the design system's own
// default — "no colour is the default, the rail slot stays reserved either way") rather than the
// field being nullable, so no DB/schema change is needed to add it.
export type PaletteColor = z.infer<typeof paletteColorSchema>;

/** The *offered* subset, not the storable one — paletteColorSchema above stays whole
 *  on purpose (a row saved with a retired colour must keep parsing, listing and painting its
 *  own rail, or "trim the palette" silently deletes rows on next launch). Picker order: chromatic
 *  hues by hue angle, grey last; the hues and their paint live in packages/theme/src/colour.ts. */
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
