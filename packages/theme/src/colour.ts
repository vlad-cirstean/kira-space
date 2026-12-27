// The one colour module: identity (`--kira-hue-*`) palette;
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

function inkVar(hue: Hue): string {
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
  BAND_INTERACTIVE,
} from './bandClasses';
