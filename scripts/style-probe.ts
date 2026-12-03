#!/usr/bin/env bun
/**
 * Computed-style probe for CSS conversions.
 *   bun scripts/style-probe.ts diff <beforeDir> <afterDir> [<beforeRerunDir>]   exit 1 on any
 *   difference;
 *     the optional rerun of the before build masks run-to-run noise
 *   bun scripts/style-probe.ts site <outDir>                 dumps a running `astro preview` (port
 *   4329)
 * App dumps come from `KIRA_STYLE_PROBE=<dir>` during Playwright runs (testing/ui/styleProbe.ts).
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { devices, webkit } from '@playwright/test';
import {
  dumpComputedStyles,
  type StyleDump,
} from '../packages/workbench/src/testing/ui/styleProbe.ts';

const ORIGIN = 'http://127.0.0.1:4329/kira-space';

function load(dir: string, name: string): StyleDump | undefined {
  try {
    return JSON.parse(readFileSync(join(dir, name), 'utf8')) as StyleDump;
  } catch {
    return undefined;
  }
}

function jsonFiles(dir: string): string[] {
  return readdirSync(dir).filter((n) => n.endsWith('.json'));
}

// The minifier rewrites a literal `90ms` custom-property value to `.09s`; same time, so compare in
// ms.
function normalise(value: string): string {
  const m = /^(-?[\d.]+)(ms|s)$/.exec(value);
  return m ? `${Number(m[1]) * (m[2] === 's' ? 1000 : 1)}ms` : value;
}

// Monaco icon and theme vars land on or off an element depending on stylesheet load order, and
// Reka's popper vars follow the viewport: both vary run to run on an unchanged build.
const IGNORED_PROP = /^--(?:vscode|monaco-editor|reka)-/;

const parsed = new WeakMap<StyleDump, Map<number, Map<string, string>>>();

function props(dump: StyleDump, key: string): Map<string, string> {
  const id = dump.elements[key];
  if (id === undefined) return new Map();
  const byId = parsed.get(dump) ?? new Map<number, Map<string, string>>();
  parsed.set(dump, byId);
  let m = byId.get(id);
  if (!m) {
    m = new Map();
    for (const line of (dump.table[id] ?? '').split('\n')) {
      const i = line.indexOf(':');
      const prop = line.slice(0, i);
      if (!IGNORED_PROP.test(prop)) m.set(prop, normalise(line.slice(i + 1)));
    }
    byId.set(id, m);
  }
  return m;
}

/** Element/property pairs that differ between two runs of the same build: the run's own noise. */
function noiseMask(a: StyleDump, b: StyleDump): Set<string> {
  const mask = new Set<string>();
  for (const key of new Set([...Object.keys(a.elements), ...Object.keys(b.elements)])) {
    const pa = props(a, key);
    const pb = props(b, key);
    if (!pa.size || !pb.size) mask.add(`${key}\0`);
    for (const p of new Set([...pa.keys(), ...pb.keys()])) {
      if (pa.get(p) !== pb.get(p)) mask.add(`${key}\0${p}`);
    }
  }
  return mask;
}

/** Prints and counts the differences of one file pair, ignoring `mask`. */
function compareDumps(f: string, a: StyleDump, b: StyleDump, mask: ReadonlySet<string>): number {
  let problems = 0;
  for (const key of new Set([...Object.keys(a.elements), ...Object.keys(b.elements)])) {
    if (mask.has(`${key}\0`)) continue;
    const pa = props(a, key);
    const pb = props(b, key);
    if (!pa.size || !pb.size) {
      console.log(`${f}: ${key}: element only in ${pa.size ? 'before' : 'after'}`);
      problems++;
      continue;
    }
    const changed: string[] = [];
    for (const p of new Set([...pa.keys(), ...pb.keys()])) {
      if (pa.get(p) !== pb.get(p) && !mask.has(`${key}\0${p}`)) {
        changed.push(`${p}: ${pa.get(p)} -> ${pb.get(p)}`);
      }
    }
    if (changed.length) {
      console.log(`${f}: ${key}\n  ${changed.join('\n  ')}`);
      problems++;
    }
  }
  return problems;
}

/** With `noiseDir` (a second run of the before build), noisy element/property pairs are ignored and
 *  a file absent from it is skipped as unverifiable. Without it, every difference counts. */
function diff(beforeDir: string, afterDir: string, noiseDir?: string): number {
  const beforeFiles = new Set(jsonFiles(beforeDir));
  const afterFiles = new Set(jsonFiles(afterDir));
  let problems = 0;
  let compared = 0;
  let skipped = 0;
  for (const f of new Set([...beforeFiles, ...afterFiles])) {
    const a = beforeFiles.has(f) ? load(beforeDir, f) : undefined;
    const b = afterFiles.has(f) ? load(afterDir, f) : undefined;
    const n = noiseDir ? load(noiseDir, f) : undefined;
    if (noiseDir && !n) {
      skipped++;
    } else if (!a || !b) {
      console.log(`only in ${a ? 'before' : 'after'}: ${f}`);
      problems++;
    } else {
      compared++;
      problems += compareDumps(f, a, b, n ? noiseMask(a, n) : new Set<string>());
    }
  }
  const verdict = problems ? `${problems} difference(s)` : 'no differences';
  console.log(`${verdict} (${compared} files compared, ${skipped} skipped as unverifiable)`);
  return problems;
}

async function site(outDir: string): Promise<void> {
  const browser = await webkit.launch();
  const viewports = {
    desktop: { viewport: { width: 1280, height: 800 } },
    phone: { ...devices['iPhone 15'], viewport: { width: 375, height: 812 }, deviceScaleFactor: 2 },
  } as const;
  const pages = ['/', '/build/', '/docs/'];
  for (const [vp, opts] of Object.entries(viewports)) {
    for (const motion of ['reduce', 'no-preference'] as const) {
      const ctx = await browser.newContext({ ...opts, reducedMotion: motion });
      for (const path of pages) {
        const page = await ctx.newPage();
        await page.goto(`${ORIGIN}${path}`, { waitUntil: 'networkidle' });
        // Entrance animations are mid-flight otherwise; jump finite ones to their end state.
        await page.evaluate(() => {
          for (const a of document.getAnimations()) {
            try {
              a.finish();
            } catch {
              // infinite animation: leave as is
            }
          }
        });
        const slug = `${path.replace(/\W+/g, '_')}.${vp}.${motion}`;
        await dumpComputedStyles(page, join(outDir, `${slug}.json`));
        await page.close();
      }
      await ctx.close();
    }
  }
  await browser.close();
}

const [cmd, a, b, c] = process.argv.slice(2);
if (cmd === 'diff' && a && b) process.exit(diff(a, b, c) ? 1 : 0);
else if (cmd === 'site' && a) await site(a);
else {
  console.error(
    'usage: style-probe.ts diff <beforeDir> <afterDir> [<beforeRerunDir>] | site <outDir>',
  );
  process.exit(2);
}
