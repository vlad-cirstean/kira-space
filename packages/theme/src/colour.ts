import { type OfferedColor, PALETTE_COLOR_CHOICES } from '@shared/domain/color';
import { t } from './i18n/index.ts';

// The one colour module. Two palettes, each edited in its own block of tokens.css:
//   identity (`--kira-hue-*`): task slots, repos, connections, environments, scripts, terminals;
//   status (`--kira-task-status-*`): task statuses only.
// Neither holds hex here: class maps are literal (Tailwind emits only scanned literals) and band
// grounds travel as `var()` references. Mirrored by /internal/palette/palette.go.

// --- Identity palette ---

/** Task slot order, farthest-first on the rest band. */
export const TASK_HUES = [
  'red',
  'teal',
  'amber',
  'violet',
  'blue',
  'orange',
  'magenta',
  'green',
  'lime',
  'sky',
] as const;
export type Hue = (typeof TASK_HUES)[number] | 'grey';

/** Picker order: chromatic hues by hue angle, grey last. */
export const PICKER_HUES: readonly Hue[] = PALETTE_COLOR_CHOICES.filter(
  (c): c is Hue => c !== 'none',
);

const LEGACY: Record<string, Hue> = { olive: 'lime', cyan: 'sky', indigo: 'blue' };

export function hueOfSlot(slot: number): Hue {
  return TASK_HUES[((slot % TASK_HUES.length) + TASK_HUES.length) % TASK_HUES.length] as Hue;
}

// 'none' is a real stored value (the default), so a mark is painted only when this returns a hue.
export function hueOfName(name: string | null | undefined): Hue | null {
  if (!name) return null;
  const legacy = LEGACY[name];
  if (legacy) return legacy;
  return name === 'grey' || (TASK_HUES as readonly string[]).includes(name) ? (name as Hue) : null;
}

export function inkVar(hue: Hue): string {
  return `var(--kira-hue-${hue})`;
}

/** The `--band` / `--band-hover` custom properties a banded surface reads. */
export function bandStyle(hue: Hue | null | undefined): Record<string, string> | undefined {
  return hue
    ? {
        '--band': `var(--kira-hue-${hue}-band)`,
        '--band-hover': `var(--kira-hue-${hue}-band-hover)`,
      }
    : undefined;
}

export {
  BAND,
  BAND_ACTIVE,
  BAND_INTERACTIVE,
  SELECTION_RING,
  SELECTION_ROW,
  SWATCH_RING,
} from './bandClasses';

const HUE_BG: Record<Hue, string> = {
  red: 'bg-hue-red',
  teal: 'bg-hue-teal',
  amber: 'bg-hue-amber',
  violet: 'bg-hue-violet',
  blue: 'bg-hue-blue',
  orange: 'bg-hue-orange',
  magenta: 'bg-hue-magenta',
  green: 'bg-hue-green',
  lime: 'bg-hue-lime',
  sky: 'bg-hue-sky',
  grey: 'bg-hue-grey',
};

export const HUE_TEXT: Record<Hue, string> = {
  red: 'text-hue-red',
  teal: 'text-hue-teal',
  amber: 'text-hue-amber',
  violet: 'text-hue-violet',
  blue: 'text-hue-blue',
  orange: 'text-hue-orange',
  magenta: 'text-hue-magenta',
  green: 'text-hue-green',
  lime: 'text-hue-lime',
  sky: 'text-hue-sky',
  grey: 'text-hue-grey',
};

/** Picker swatch: the colour, kept when checked (RadioGroupItem would turn it primary). */
export const HUE_SWATCH: Record<Hue, string> = {
  red: 'bg-hue-red data-[state=checked]:bg-hue-red',
  teal: 'bg-hue-teal data-[state=checked]:bg-hue-teal',
  amber: 'bg-hue-amber data-[state=checked]:bg-hue-amber',
  violet: 'bg-hue-violet data-[state=checked]:bg-hue-violet',
  blue: 'bg-hue-blue data-[state=checked]:bg-hue-blue',
  orange: 'bg-hue-orange data-[state=checked]:bg-hue-orange',
  magenta: 'bg-hue-magenta data-[state=checked]:bg-hue-magenta',
  green: 'bg-hue-green data-[state=checked]:bg-hue-green',
  lime: 'bg-hue-lime data-[state=checked]:bg-hue-lime',
  sky: 'bg-hue-sky data-[state=checked]:bg-hue-sky',
  grey: 'bg-hue-grey data-[state=checked]:bg-hue-grey',
};

const SWATCH_NONE =
  'swatch-none border-[color:var(--kira-fg-muted)] data-[state=checked]:border-[color:var(--kira-fg-muted)] data-[state=checked]:bg-transparent';

export function swatchClass(color: string): string {
  const hue = hueOfName(color);
  return hue ? HUE_SWATCH[hue] : color === 'none' ? SWATCH_NONE : '';
}

/** Picker swatch mark: the colour as a dot, an empty ring for no colour. Every other identity
 *  surface paints the owner's band (`bandStyle`, the `banded` variants, `ColourChip`). */
export type ColorMark = 'swatch';

const MARK_SHAPE: Record<ColorMark, string> = {
  swatch: 'size-2.5 rounded-full shrink-0',
};

export function colorMarkClass(mark: ColorMark, color: string | null | undefined): string {
  const hue = hueOfName(color);
  return hue
    ? `${MARK_SHAPE[mark]} ${HUE_BG[hue]}`
    : `${MARK_SHAPE[mark]} bg-none border border-border`;
}

/** Connection icon colour; no colour reads muted. */
export function inkTextClass(color: string | null | undefined): string {
  const hue = hueOfName(color);
  return hue ? HUE_TEXT[hue] : 'text-muted-foreground';
}

// --- Status palette (task statuses only) ---

/** Display and picker order; also the "first unused" order for a new status. */
export const STATUS_COLORS = [
  'grey',
  'red',
  'orange',
  'amber',
  'green',
  'cyan',
  'blue',
  'purple',
  'pink',
] as const;
export type StatusColour = (typeof STATUS_COLORS)[number];

// Chip: fixed 84px, 16% tint of the ink with the ink as text, so rows of chips align.
const CHIP = 'w-21 justify-center overflow-hidden font-medium';
export const STATUS_CHIP_CLASS: Record<StatusColour, string> = {
  grey: `${CHIP} bg-task-status-grey/16 text-task-status-grey`,
  red: `${CHIP} bg-task-status-red/16 text-task-status-red`,
  orange: `${CHIP} bg-task-status-orange/16 text-task-status-orange`,
  amber: `${CHIP} bg-task-status-amber/16 text-task-status-amber`,
  green: `${CHIP} bg-task-status-green/16 text-task-status-green`,
  cyan: `${CHIP} bg-task-status-cyan/16 text-task-status-cyan`,
  blue: `${CHIP} bg-task-status-blue/16 text-task-status-blue`,
  purple: `${CHIP} bg-task-status-purple/16 text-task-status-purple`,
  pink: `${CHIP} bg-task-status-pink/16 text-task-status-pink`,
};

export const STATUS_TEXT_CLASS: Record<StatusColour, string> = {
  grey: 'text-task-status-grey',
  red: 'text-task-status-red',
  orange: 'text-task-status-orange',
  amber: 'text-task-status-amber',
  green: 'text-task-status-green',
  cyan: 'text-task-status-cyan',
  blue: 'text-task-status-blue',
  purple: 'text-task-status-purple',
  pink: 'text-task-status-pink',
};

export const STATUS_DOT_CLASS: Record<StatusColour, string> = {
  grey: 'bg-task-status-grey',
  red: 'bg-task-status-red',
  orange: 'bg-task-status-orange',
  amber: 'bg-task-status-amber',
  green: 'bg-task-status-green',
  cyan: 'bg-task-status-cyan',
  blue: 'bg-task-status-blue',
  purple: 'bg-task-status-purple',
  pink: 'bg-task-status-pink',
};

/** Picker swatch: the dot, kept in its colour when checked. */
export const STATUS_SWATCH_CLASS: Record<StatusColour, string> = {
  grey: 'bg-task-status-grey data-[state=checked]:bg-task-status-grey',
  red: 'bg-task-status-red data-[state=checked]:bg-task-status-red',
  orange: 'bg-task-status-orange data-[state=checked]:bg-task-status-orange',
  amber: 'bg-task-status-amber data-[state=checked]:bg-task-status-amber',
  green: 'bg-task-status-green data-[state=checked]:bg-task-status-green',
  cyan: 'bg-task-status-cyan data-[state=checked]:bg-task-status-cyan',
  blue: 'bg-task-status-blue data-[state=checked]:bg-task-status-blue',
  purple: 'bg-task-status-purple data-[state=checked]:bg-task-status-purple',
  pink: 'bg-task-status-pink data-[state=checked]:bg-task-status-pink',
};

/** The picker's name for a colour ('Blue'); `none` reads as "No colour". */
export function colourLabel(color: OfferedColor | StatusColour): string {
  return color === 'none' ? t('common.field.noColour.label') : t(`common.colour.${color}.label`);
}
