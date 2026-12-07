import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { PALETTE_COLOR_CHOICES, paletteColorSchema } from '@shared/domain/color';
import { hueOfName, STATUS_COLORS, TASK_HUES } from '@theme/colour';

// Own OKLab and WCAG helpers; also pins the TS, Go and SQL name lists to the token order.

const read = (rel: string): string =>
  readFileSync(new URL(`../../../../${rel}`, import.meta.url), 'utf8');
const tokens = read('packages/theme/src/tokens.css');
const rawToken = (name: string): string => {
  const m = tokens.match(new RegExp(`--kira-${name}:\\s*([^;]+);`));
  if (!m?.[1]) throw new Error(`token ${name} missing`);
  return m[1].trim();
};
/** Token value with `var(--kira-x)` chains resolved to hex. */
const token = (name: string): string => {
  const v = rawToken(name);
  const ref = v.match(/^var\(--kira-([\w-]+)\)$/);
  return ref?.[1] ? token(ref[1]) : v;
};
const num = (name: string): number => Number.parseFloat(token(name));

// OKLCH recipe per hue in TASK_HUES order: hue angle, ink lightness, ink chroma. Lightness varies
// so close hues (warm four, teal/green/lime/sky) stay apart.
const HUE_INK: readonly (readonly [number, number, number])[] = [
  [20, 0.74, 0.12], // red
  [200, 0.65, 0.1], // teal
  [92, 0.77, 0.11], // amber
  [308, 0.75, 0.13], // violet
  [272, 0.62, 0.13], // blue
  [56, 0.62, 0.12], // orange
  [344, 0.64, 0.14], // magenta
  [164, 0.72, 0.14], // green
  [128, 0.65, 0.12], // lime
  [236, 0.75, 0.14], // sky
];
const bandL = (inkL: number): number => num('hue-band-l') + num('hue-band-l-slope') * (inkL - 0.68);

type Rgb = [number, number, number];
const rgbOf = (hex: string): Rgb =>
  [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const lin = (c: number): number => {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};
const luminance = (hex: string): number => {
  const [r, g, b] = rgbOf(hex);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
};
const contrast = (a: string, b: string): number => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
};
type Lab = [number, number, number];
const oklab = (hex: string): Lab => {
  const [r, g, b] = rgbOf(hex).map(lin) as Rgb;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
};
const dist = (a: string, b: string): number => {
  const [p, q] = [oklab(a), oklab(b)];
  return Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]);
};
const chromaOf = (hex: string): number => Math.hypot(oklab(hex)[1], oklab(hex)[2]);

const gamma = (v: number): number => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);
// OKLCH to sRGB channels (unclamped, 0-1).
const srgbOf = (L: number, C: number, hue: number): Rgb => {
  const a = C * Math.cos((hue * Math.PI) / 180);
  const b = C * Math.sin((hue * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    gamma(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    gamma(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    gamma(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ];
};
const inGamut = (c: Rgb): boolean => c.every((v) => v >= -0.0005 && v <= 1.0005);
/** Band recipe: fixed lightness, chroma clamped down until the colour fits sRGB. */
const recipe = (L: number, C: number, hue: number): Rgb => {
  let lo = 0;
  let hi = C;
  if (inGamut(srgbOf(L, hi, hue))) lo = hi;
  else
    for (let i = 0; i < 30; i++) {
      const mid = (lo + hi) / 2;
      if (inGamut(srgbOf(L, mid, hue))) lo = mid;
      else hi = mid;
    }
  return srgbOf(L, lo, hue).map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255)) as Rgb;
};

const bg = token('bg');
const chrome = token('bg-chrome');
const GROUNDS = ['bg-chrome', 'bg-dialog', 'bg', 'bg-elevated', 'bg-input'].map(token);
const TEXT = ['fg', 'fg-muted', 'fg-subtle'].map(token);
const pairs = (list: readonly string[]): number[] =>
  list.flatMap((a, i) => list.slice(i + 1).map((b) => dist(a, b)));

/** Ink at 16% over a ground: the status chip fill. */
const tintOf = (ink: string, ground: string): string => {
  const [i, g] = [rgbOf(ink), rgbOf(ground)];
  const mix = i.map((c, k) => Math.round(c * 0.16 + (g[k] as number) * 0.84));
  return `#${mix.map((c) => c.toString(16).padStart(2, '0')).join('')}`;
};

const INK = TASK_HUES.map((h) => token(`hue-${h}`));
const TASK_BAND = TASK_HUES.map((h) => token(`hue-${h}-band`));
const TASK_BAND_HOVER = TASK_HUES.map((h) => token(`hue-${h}-band-hover`));
const BANDS = [...TASK_BAND, ...TASK_BAND_HOVER];

/** The ordered names of a `--kira-<prefix>-<name>:` token block. */
const blockNames = (prefix: string, exclude: RegExp): string[] =>
  [...tokens.matchAll(new RegExp(`--kira-${prefix}-([a-z]+):`, 'g'))]
    .map((m) => m[1] as string)
    .filter((n) => !exclude.test(n));

/** The quoted names of a Go array literal `var <name> = [...]string{...}`. */
const goNames = (name: string): string[] => {
  const m = read('internal/palette/palette.go').match(
    new RegExp(`${name} = \\[\\.\\.\\.\\]string\\{([^}]*)\\}`),
  );
  if (!m?.[1]) throw new Error(`go ${name} missing`);
  return [...m[1].matchAll(/"(\w+)"/g)].map((x) => x[1] as string);
};

describe('identity palette', () => {
  test('10 inks, 10 rest bands, 10 hover bands', () => {
    expect(INK.length).toBe(10);
    expect(TASK_BAND.length).toBe(10);
    expect(TASK_BAND_HOVER.length).toBe(10);
    expect(bg).toMatch(/^#/);
  });

  test('ink and band hex match the OKLCH recipes in tokens.css', () => {
    const near = (hex: string, want: Rgb): void => {
      const got = rgbOf(hex);
      for (let k = 0; k < 3; k++)
        expect(Math.abs((got[k] as number) - (want[k] as number))).toBeLessThanOrEqual(1);
    };
    HUE_INK.forEach(([h, L, C], i) => {
      near(INK[i] as string, recipe(L, C, h));
      near(TASK_BAND[i] as string, recipe(bandL(L), num('hue-band-c'), h));
      near(
        TASK_BAND_HOVER[i] as string,
        recipe(bandL(L) + num('hue-band-l-hover'), num('hue-band-c-hover'), h),
      );
    });
  });

  test('inks, bands and 16% tints keep a clear distance for every task hue pair', () => {
    const tint16 = INK.map((ink) => tintOf(ink, bg));
    expect(Math.min(...pairs(INK))).toBeGreaterThanOrEqual(0.1);
    expect(Math.min(...pairs(TASK_BAND))).toBeGreaterThanOrEqual(0.045);
    expect(Math.min(...pairs(TASK_BAND_HOVER))).toBeGreaterThanOrEqual(0.045);
    expect(Math.min(...pairs(tint16))).toBeGreaterThanOrEqual(0.02);
  });

  test('Go slot-distance table mirrors the ink tokens', () => {
    const m = read('internal/palette/palette.go').match(/taskInkHex = \[\.\.\.\]string\{([^}]*)\}/);
    const hexes = [...(m?.[1] ?? '').matchAll(/"(#[0-9a-f]{6})"/g)].map((x) => x[1]);
    expect(hexes).toEqual(INK);
  });

  test('text stays readable on every band', () => {
    for (const band of BANDS)
      for (const fg of TEXT) expect(contrast(fg, band)).toBeGreaterThanOrEqual(4.5);
  });

  test('inks read on chrome and share one weight', () => {
    for (const ink of INK) expect(contrast(ink, chrome)).toBeGreaterThanOrEqual(4.5);
    const cs = INK.map(chromaOf);
    const ls = INK.map((h) => oklab(h)[0]);
    expect(Math.max(...cs) - Math.min(...cs)).toBeLessThanOrEqual(0.1);
    expect(Math.max(...ls) - Math.min(...ls)).toBeLessThanOrEqual(0.16);
  });

  test('TASK_HUES order is the token block order and the Go slot order', () => {
    const hues: string[] = [...TASK_HUES];
    expect(hues).toEqual(blockNames('hue', /^(grey|band)$/));
    expect(hues).toEqual(goNames('taskHues'));
  });

  test('every name maps to a hue; the legacy three map as decided', () => {
    for (const name of paletteColorSchema.options) {
      const hue = hueOfName(name);
      if (name === 'none') expect(hue).toBeNull();
      else expect([...TASK_HUES, 'grey']).toContain(hue as string);
    }
    expect([hueOfName('olive'), hueOfName('cyan'), hueOfName('indigo')]).toEqual([
      'lime',
      'sky',
      'blue',
    ]);
    expect(hueOfName('mauve')).toBeNull();
    expect(PALETTE_COLOR_CHOICES.length).toBe(12);
  });
});

describe('task status palette', () => {
  const NAMES = [...STATUS_COLORS];
  const STATUS = NAMES.map((n) => token(`task-status-${n}`));
  const CHROMATIC = STATUS.filter((_, i) => NAMES[i] !== 'grey');
  const sql = read(
    'apps/kira-space/internal/storage/migrations/0113_p766_status_colours.sql',
  ).match(/CHECK \(color IN \(([^)]*)\)\)/);

  test('9 tokens in STATUS_COLORS, Go and CHECK order', () => {
    expect(NAMES.length).toBe(9);
    expect(blockNames('task-status', /^$/)).toEqual(NAMES);
    expect(goNames('statusColors')).toEqual(NAMES);
    expect([...(sql?.[1] ?? '').matchAll(/'(\w+)'/g)].map((m) => m[1])).toEqual(NAMES);
  });

  test('inks read on every ground and band', () => {
    for (const ink of STATUS)
      for (const ground of [...GROUNDS, ...BANDS])
        expect(contrast(ink, ground)).toBeGreaterThanOrEqual(4.5);
  });

  const tint = tintOf;
  test('chip text reads on its own tint over every ground and band', () => {
    for (const ink of STATUS)
      for (const ground of [...GROUNDS, ...BANDS])
        expect(contrast(ink, tint(ink, ground))).toBeGreaterThanOrEqual(3.5);
  });

  test('stronger than the task inks and apart from them and each other', () => {
    const taskChroma = Math.max(...INK.map(chromaOf));
    for (const ink of CHROMATIC) {
      expect(chromaOf(ink)).toBeGreaterThanOrEqual(0.14);
      expect(chromaOf(ink)).toBeGreaterThan(taskChroma);
    }
    for (const ink of STATUS)
      for (const t of INK) expect(dist(ink, t)).toBeGreaterThanOrEqual(0.075);
    expect(Math.min(...pairs(STATUS))).toBeGreaterThanOrEqual(0.1);
  });
});
