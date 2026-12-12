import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { PALETTE_COLOR_CHOICES, paletteColorSchema } from '@shared/domain/color';
import { hueOfName, STATUS_COLORS, TASK_HUES } from '@theme/colour';

// Own OKLab, CIEDE2000 and WCAG helpers; also pins the TS, Go and SQL name lists to the token
// order.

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

// OKLCH recipe per hue in TASK_HUES order: ink hue, lightness, chroma, then band hue, lightness,
// chroma. Inks share one chroma and alternate dark and light between neighbours so close hues stay
// apart; bands sit at the gamut floor or 0.06.
const HUE: readonly (readonly [number, number, number, number, number, number])[] = [
  [21.4, 0.76, 0.128, 22.9, 0.268, 0.06], // red
  [187.2, 0.688, 0.12, 186.4, 0.255, 0.044], // teal
  [80.4, 0.76, 0.127, 86.1, 0.235, 0.045], // amber
  [301.3, 0.76, 0.13, 295.2, 0.262, 0.061], // violet
  [259.3, 0.64, 0.116, 254.0, 0.236, 0.061], // blue
  [50.4, 0.641, 0.126, 56.0, 0.266, 0.059], // orange
  [345.5, 0.64, 0.127, 344.3, 0.235, 0.06], // magenta
  [145.2, 0.76, 0.13, 147.9, 0.253, 0.06], // green
  [114.1, 0.64, 0.13, 114.1, 0.256, 0.058], // lime
  [225.5, 0.76, 0.13, 226.6, 0.257, 0.049], // sky
];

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

/** sRGB hex to CIELAB, D65. */
const cielab = (hex: string): Lab => {
  const [r, g, b] = rgbOf(hex).map(lin) as Rgb;
  const xyz = [
    (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047,
    0.2126729 * r + 0.7151522 * g + 0.072175 * b,
    (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883,
  ].map((t) => (t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116)) as Rgb;
  return [116 * xyz[1] - 16, 500 * (xyz[0] - xyz[1]), 200 * (xyz[1] - xyz[2])];
};
const rad = (d: number): number => (d * Math.PI) / 180;
const degOf = (a: number, b: number): number => {
  const h = (Math.atan2(b, a) * 180) / Math.PI;
  return h < 0 ? h + 360 : h;
};
/** CIEDE2000 (Sharma 2005) between two sRGB hex colours. */
const de2000 = (x: string, y: string): number => {
  const [L1, a1, b1] = cielab(x);
  const [L2, a2, b2] = cielab(y);
  const cBar = (Math.hypot(a1, b1) + Math.hypot(a2, b2)) / 2;
  const g = 0.5 * (1 - Math.sqrt(cBar ** 7 / (cBar ** 7 + 25 ** 7)));
  const [ap1, ap2] = [(1 + g) * a1, (1 + g) * a2];
  const [c1, c2] = [Math.hypot(ap1, b1), Math.hypot(ap2, b2)];
  const [h1, h2] = [c1 === 0 ? 0 : degOf(ap1, b1), c2 === 0 ? 0 : degOf(ap2, b2)];
  let dh = h2 - h1;
  if (c1 * c2 === 0) dh = 0;
  else if (dh > 180) dh -= 360;
  else if (dh < -180) dh += 360;
  const dL = L2 - L1;
  const dC = c2 - c1;
  const dH = 2 * Math.sqrt(c1 * c2) * Math.sin(rad(dh / 2));
  const lBar = (L1 + L2) / 2;
  const cBarP = (c1 + c2) / 2;
  let hBar = h1 + h2;
  if (c1 * c2 !== 0) {
    if (Math.abs(h1 - h2) <= 180) hBar /= 2;
    else hBar = (hBar + (hBar < 360 ? 360 : -360)) / 2;
  }
  const t =
    1 -
    0.17 * Math.cos(rad(hBar - 30)) +
    0.24 * Math.cos(rad(2 * hBar)) +
    0.32 * Math.cos(rad(3 * hBar + 6)) -
    0.2 * Math.cos(rad(4 * hBar - 63));
  const sl = 1 + (0.015 * (lBar - 50) ** 2) / Math.sqrt(20 + (lBar - 50) ** 2);
  const sc = 1 + 0.045 * cBarP;
  const sh = 1 + 0.015 * cBarP * t;
  const rt =
    -2 *
    Math.sqrt(cBarP ** 7 / (cBarP ** 7 + 25 ** 7)) *
    Math.sin(rad(60 * Math.exp(-(((hBar - 275) / 25) ** 2))));
  return Math.sqrt((dL / sl) ** 2 + (dC / sc) ** 2 + (dH / sh) ** 2 + rt * (dC / sc) * (dH / sh));
};
/** 'ok' when every pair is at least `min` apart, else the worst pair and its value. */
const apart = (list: readonly string[], names: readonly string[], min: number): string => {
  let worst = { d: Number.POSITIVE_INFINITY, at: '' };
  for (let i = 0; i < list.length; i++)
    for (let j = i + 1; j < list.length; j++) {
      const d = de2000(list[i] as string, list[j] as string);
      if (d < worst.d) worst = { d, at: `${names[i]}-${names[j]}` };
    }
  return worst.d >= min ? 'ok' : `${worst.at} ${worst.d.toFixed(1)}`;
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
    HUE.forEach(([inkH, inkL, inkC, bandH, bandL, bandC], i) => {
      near(INK[i] as string, recipe(inkL, inkC, inkH));
      near(TASK_BAND[i] as string, recipe(bandL, bandC, bandH));
      near(TASK_BAND_HOVER[i] as string, recipe(bandL + num('hue-band-l-hover'), bandC, bandH));
    });
  });

  test('inks, bands and 16% tints keep a clear distance for every task hue pair', () => {
    const tint16 = INK.map((ink) => tintOf(ink, bg));
    const names = [...TASK_HUES];
    // CIEDE2000: ink pairs >= 20, rest and hover band pairs >= 10 (equal intensity caps bands
    // near 9).
    expect(apart(INK, names, 20)).toBe('ok');
    expect(apart(TASK_BAND, names, 10)).toBe('ok');
    expect(apart(TASK_BAND_HOVER, names, 10)).toBe('ok');
    expect(Math.min(...pairs(tint16))).toBeGreaterThanOrEqual(0.02);
  });

  test('Go slot-distance table mirrors the rest band tokens', () => {
    const m = read('internal/palette/palette.go').match(
      /taskBandHex = \[\.\.\.\]string\{([^}]*)\}/,
    );
    const hexes = [...(m?.[1] ?? '').matchAll(/"(#[0-9a-f]{6})"/g)].map((x) => x[1]);
    expect(hexes).toEqual(TASK_BAND);
  });

  test('text stays readable on every band', () => {
    for (const band of BANDS)
      for (const fg of TEXT) expect(contrast(fg, band)).toBeGreaterThanOrEqual(4.5);
  });

  test('inks read on chrome and share one weight', () => {
    for (const ink of INK) expect(contrast(ink, chrome)).toBeGreaterThanOrEqual(4.5);
    const cs = INK.map(chromaOf);
    const ls = INK.map((h) => oklab(h)[0]);
    expect(Math.max(...cs) - Math.min(...cs)).toBeLessThanOrEqual(0.015);
    expect(Math.max(...ls) - Math.min(...ls)).toBeLessThanOrEqual(0.125);
  });

  test('bands share one weight', () => {
    const cs = TASK_BAND.map(chromaOf);
    const ls = TASK_BAND.map((h) => oklab(h)[0]);
    expect(Math.max(...cs) - Math.min(...cs)).toBeLessThanOrEqual(0.021);
    expect(Math.max(...ls) - Math.min(...ls)).toBeLessThanOrEqual(0.035);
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
