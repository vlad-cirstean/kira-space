import type { OfferedColor } from '@shared/domain/color';
import { t } from './i18n/index.ts';

// The one colour module: identity (`--kira-hue-*`) and status (`--kira-task-status-*`) palettes;
// class maps stay literal for Tailwind's scan. Mirrors /internal/palette/palette.go.

/** Task slot order: start slot and tie-break only; Go picks the slot farthest from live bands. */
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

const LEGACY: Record<string, Hue> = { olive: 'lime', cyan: 'sky', indigo: 'blue' };

export function hueOfSlot(slot: number): Hue {
  return TASK_HUES[((slot % TASK_HUES.length) + TASK_HUES.length) % TASK_HUES.length] as Hue;
}

// 'none' is a stored default: paint a mark only when this returns a hue.
export function hueOfName(name: string | null | undefined): Hue | null {
  if (!name) return null;
  const legacy = LEGACY[name];
  if (legacy) return legacy;
  return name === 'grey' || (TASK_HUES as readonly string[]).includes(name) ? (name as Hue) : null;
}

export function inkVar(hue: Hue): string {
  return `var(--kira-hue-${hue})`;
}

/** The `--band` / `--band-hover` / `--band-ink` custom properties a banded surface reads. */
export function bandStyle(hue: Hue | null | undefined): Record<string, string> | undefined {
  return hue
    ? {
        '--band': `var(--kira-hue-${hue}-band)`,
        '--band-hover': `var(--kira-hue-${hue}-band-hover)`,
        '--band-ink': inkVar(hue),
      }
    : undefined;
}

export {
  BAND,
  BAND_ACTIVE,
  BAND_INTERACTIVE,
  SELECTION_ROW,
  SWATCH_RING,
} from './bandClasses';

const HUE_BAND_BG: Record<Hue, string> = {
  red: 'bg-hue-red-band border border-border',
  teal: 'bg-hue-teal-band border border-border',
  amber: 'bg-hue-amber-band border border-border',
  violet: 'bg-hue-violet-band border border-border',
  blue: 'bg-hue-blue-band border border-border',
  orange: 'bg-hue-orange-band border border-border',
  magenta: 'bg-hue-magenta-band border border-border',
  green: 'bg-hue-green-band border border-border',
  lime: 'bg-hue-lime-band border border-border',
  sky: 'bg-hue-sky-band border border-border',
  grey: 'bg-hue-grey-band border border-border',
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

/** Picker swatch: paints the rest band its owner wears, framed by the border token; keeps it when
 * checked (RadioGroupItem would turn it primary). */
export const HUE_SWATCH: Record<Hue, string> = {
  red: 'bg-hue-red-band border-border data-[state=checked]:bg-hue-red-band data-[state=checked]:border-border',
  teal: 'bg-hue-teal-band border-border data-[state=checked]:bg-hue-teal-band data-[state=checked]:border-border',
  amber:
    'bg-hue-amber-band border-border data-[state=checked]:bg-hue-amber-band data-[state=checked]:border-border',
  violet:
    'bg-hue-violet-band border-border data-[state=checked]:bg-hue-violet-band data-[state=checked]:border-border',
  blue: 'bg-hue-blue-band border-border data-[state=checked]:bg-hue-blue-band data-[state=checked]:border-border',
  orange:
    'bg-hue-orange-band border-border data-[state=checked]:bg-hue-orange-band data-[state=checked]:border-border',
  magenta:
    'bg-hue-magenta-band border-border data-[state=checked]:bg-hue-magenta-band data-[state=checked]:border-border',
  green:
    'bg-hue-green-band border-border data-[state=checked]:bg-hue-green-band data-[state=checked]:border-border',
  lime: 'bg-hue-lime-band border-border data-[state=checked]:bg-hue-lime-band data-[state=checked]:border-border',
  sky: 'bg-hue-sky-band border-border data-[state=checked]:bg-hue-sky-band data-[state=checked]:border-border',
  grey: 'bg-hue-grey-band border-border data-[state=checked]:bg-hue-grey-band data-[state=checked]:border-border',
};

const SWATCH_NONE =
  'swatch-none border-[color:var(--kira-fg-muted)] data-[state=checked]:border-[color:var(--kira-fg-muted)] data-[state=checked]:bg-transparent';

export function swatchClass(color: string): string {
  const hue = hueOfName(color);
  return hue ? HUE_SWATCH[hue] : color === 'none' ? SWATCH_NONE : '';
}

/** Picker swatch mark: a dot painting the rest band the owner's surfaces wear (`bandStyle`), the
 * slash for none. */
export type ColorMark = 'swatch';

const MARK_SHAPE: Record<ColorMark, string> = {
  swatch: 'size-2.5 rounded-full shrink-0',
};

export function colorMarkClass(mark: ColorMark, color: string | null | undefined): string {
  const hue = hueOfName(color);
  return hue ? `${MARK_SHAPE[mark]} ${HUE_BAND_BG[hue]}` : `${MARK_SHAPE[mark]} swatch-none`;
}

export function inkTextClass(color: string | null | undefined): string {
  const hue = hueOfName(color);
  return hue ? HUE_TEXT[hue] : 'text-muted-foreground';
}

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

export function colourLabel(color: OfferedColor | StatusColour): string {
  return color === 'none' ? t('common.field.noColour.label') : t(`common.colour.${color}.label`);
}
