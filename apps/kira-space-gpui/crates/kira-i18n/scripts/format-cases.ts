#!/usr/bin/env bun
// Writes what the web's format functions answer, per locale and zone. ICU locale data differs by
// platform: on macOS this writes testdata/format-cases.json, on Linux only the cases that answer
// differently, to testdata/format-cases.linux.json.
// Bun ignores the process locale for Intl, so a child run swaps the default locale of the Intl
// constructors before the format modules load; the zone comes from TZ.
import { join } from 'node:path';

const LOCALES = ['en-US', 'de-DE'] as const;
const ZONES = ['UTC', 'Europe/Berlin'] as const;
const TESTDATA = join(import.meta.dir, '..', 'testdata');
const BASE = join(TESTDATA, 'format-cases.json');
const LINUX = join(TESTDATA, 'format-cases.linux.json');
const NOW = Date.UTC(2026, 9, 11, 4, 29, 57, 123);

interface Case {
  fn: string;
  args: unknown[];
  out: unknown;
}

export interface CaseSet {
  locale: string;
  zone: string;
  now: number;
  cases: Case[];
}

export type Overlay = Pick<CaseSet, 'locale' | 'zone' | 'cases'>[];

const keyOf = (c: Case): string => JSON.stringify([c.fn, c.args]);

/** `set` with the overlay's answers in place of its own. */
export function withOverlay(set: CaseSet, overlay: Overlay): CaseSet {
  const found = overlay.find((o) => o.locale === set.locale && o.zone === set.zone);
  const other = new Map(found?.cases.map((c) => [keyOf(c), c]));
  const unused = new Set(other.keys());
  const cases = set.cases.map((c) => {
    unused.delete(keyOf(c));
    return other.get(keyOf(c)) ?? c;
  });
  if (unused.size > 0) throw new Error(`format-cases: stale overlay cases ${[...unused]}`);
  return { ...set, cases };
}

/** The cases of `here` that answer differently from `base`. Both must ask the same questions. */
function difference(base: CaseSet | undefined, here: CaseSet): Overlay[number] {
  const questions = (set: CaseSet): string => JSON.stringify([set.now, set.cases.map(keyOf)]);
  if (!base || questions(base) !== questions(here))
    throw new Error('format-cases: the case list changed; regenerate the base on macOS first');
  const cases = here.cases.filter(
    (c, i) => JSON.stringify(c.out) !== JSON.stringify(base.cases[i]?.out),
  );
  return { locale: here.locale, zone: here.zone, cases };
}

const MS = [0, 0.424, 0.999, 1, 240.4, 999, 1000, 59_949, 59_950, 125_000, 3_600_000, 3_725_000];
const COMPACT_MS = [
  0, 5_000, 59_999, 60_000, 125_000, 3_599_000, 3_600_000, 3_725_000, 86_400_000, 90_000_000,
  190_000_000,
];
const BYTES = [
  -5,
  0,
  1,
  1023,
  1023.6,
  1024,
  1536,
  99.9 * 1024,
  99.96 * 1024,
  1023.95 * 1024,
  5_000_000,
  3_221_225_472,
  2048 * 1024 ** 4,
];
const PERCENT = [0, 0.05, 12.345, 99.95, 100, 250.5];
const COUNTS = [0, 7, 999, 1000, 12_345, 1_234_567, -4321, 0.5, 1234.5678, 1.0005];
const SCORES = [0, 0.82, 1.1, 1.005, 12_345.678, -0.001];
const USD = [0, 0.42, 1234.5, -3.1, 1_000_000];
const DAY = 86_400_000;
const AT = [
  NOW,
  NOW - 30_000,
  NOW - 5 * 60_000,
  NOW - 3 * 3_600_000,
  NOW - 4 * DAY,
  NOW - 45 * DAY,
  NOW - 800 * DAY,
  NOW + 10 * 60_000,
  NOW + 2 * DAY,
  Date.UTC(2026, 2, 29, 0, 30, 0),
  Date.UTC(2026, 11, 31, 23, 59, 59, 999),
];

async function run(): Promise<CaseSet> {
  const locale = process.env.FORMAT_LOCALE ?? 'en-US';
  for (const name of ['NumberFormat', 'DateTimeFormat', 'ListFormat'] as const) {
    const Original = Intl[name] as unknown as new (l?: unknown, o?: unknown) => unknown;
    const Patched = function (this: unknown, l?: unknown, o?: unknown) {
      return new Original(l ?? locale, o);
    };
    Patched.prototype = Original.prototype;
    Patched.supportedLocalesOf = (
      Original as unknown as { supportedLocalesOf: unknown }
    ).supportedLocalesOf;
    (Intl as unknown as Record<string, unknown>)[name] = Patched;
  }
  const f = await import('../../../../../packages/theme/src/format');
  const n = await import('../../../../../packages/theme/src/i18n/number');
  const i = await import('../../../../../packages/theme/src/i18n');
  const cases: Case[] = [];
  const add = (fn: string, args: unknown[], out: unknown): void => {
    cases.push({ fn, args, out });
  };
  for (const v of BYTES) add('formatBytes', [v], f.formatBytes(v));
  for (const v of PERCENT) add('formatPercent', [v], f.formatPercent(v));
  for (const v of MS) add('formatDuration', [v], f.formatDuration(v));
  for (const v of COMPACT_MS) {
    add('formatCompactDuration', [v, false], f.formatCompactDuration(v));
    add('formatCompactDuration', [v, true], f.formatCompactDuration(v, { ceil: true }));
    add('formatElapsed', [v], f.formatElapsed(v));
  }
  for (const v of USD) add('formatCurrency', [v], f.formatCurrency(v));
  for (const v of COUNTS) add('formatCount', [v], n.formatCount(v));
  for (const v of SCORES) add('formatScore', [v], n.formatScore(v));
  for (const at of AT) {
    add('formatRelative', [at, NOW], f.formatRelative(at, NOW));
    add('formatDateTime', [at], f.formatDateTime(at));
    add('formatWeekdayDate', [at], f.formatWeekdayDate(at));
    add('formatClockTime', [at], f.formatClockTime(at));
    add(
      'formatAgeCompact',
      [Math.floor(at / 1000), NOW],
      f.formatAgeCompact(Math.floor(at / 1000), NOW),
    );
    add('formatAbsoluteUtc', [Math.floor(at / 1000)], f.formatAbsoluteUtc(Math.floor(at / 1000)));
    for (const zone of ['UTC', 'Asia/Tokyo', 'America/New_York', 'Not/AZone']) {
      add('formatZonedWeekdayClock', [at, zone], f.formatZonedWeekdayClock(at, zone));
    }
  }
  for (const style of ['long', 'short'] as const) {
    add('weekdayNames', [style], f.weekdayNames(style));
    add('monthNames', [style], f.monthNames(style));
  }
  for (const v of [null, undefined, '', 'x', 0, 42]) {
    add('displayValue', [v === undefined ? null : v], f.displayValue(v));
  }
  for (const items of [[], ['a'], ['a', 'b'], ['a', 'b', 'c']])
    add('joinList', [items], i.joinList(items));
  add('joinSentences', [['One.', '', 'Two.']], i.joinSentences('One.', false, 'Two.', '', null));
  return { locale, zone: process.env.TZ ?? 'UTC', now: NOW, cases };
}

async function main(): Promise<void> {
  if (process.argv.includes('--child')) {
    process.stdout.write(JSON.stringify(await run()));
    return;
  }
  const { platform } = process;
  if (platform !== 'darwin' && platform !== 'linux')
    throw new Error(`format-cases: no answers are kept for ${platform}`);
  const sets: CaseSet[] = [];
  for (const locale of LOCALES) {
    for (const zone of ZONES) sets.push(await childSet(locale, zone));
  }
  let out = BASE;
  let data: Overlay = sets;
  if (platform === 'linux') {
    const base = (await Bun.file(BASE).json()) as CaseSet[];
    out = LINUX;
    data = sets.map((set) =>
      difference(
        base.find((b) => b.locale === set.locale && b.zone === set.zone),
        set,
      ),
    );
  }
  await Bun.write(out, `${JSON.stringify(data, null, 2)}\n`);
  // The repo formatter owns the layout of JSON files.
  const format = Bun.spawn(['bunx', 'biome', 'format', '--write', out], { stdout: 'ignore' });
  if ((await format.exited) !== 0) throw new Error('format-cases: biome format failed');
}

export async function childSet(locale: string, zone: string): Promise<CaseSet> {
  const child = Bun.spawn(['bun', import.meta.path, '--child'], {
    env: { ...process.env, FORMAT_LOCALE: locale, TZ: zone },
    stdout: 'pipe',
    stderr: 'inherit',
  });
  const text = await new Response(child.stdout).text();
  if ((await child.exited) !== 0)
    throw new Error(`format-cases child failed for ${locale} ${zone}`);
  return JSON.parse(text) as CaseSet;
}

if (import.meta.main) await main();
