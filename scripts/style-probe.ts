#!/usr/bin/env bun
/**
 * Computed-style probe for CSS conversions (P801).
 *   bun scripts/style-probe.ts diff <beforeDir> <afterDir>   exit 1 on any difference
 *   bun scripts/style-probe.ts site <outDir>                 dumps a running `astro preview` (port 4329)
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

function load(dir: string): Map<string, StyleDump> {
  const out = new Map<string, StyleDump>();
  for (const f of readdirSync(dir).filter((n) => n.endsWith('.json'))) {
    out.set(f, JSON.parse(readFileSync(join(dir, f), 'utf8')) as StyleDump);
  }
  return out;
}

// The minifier rewrites a literal `90ms` custom-property value to `.09s`; same time, so compare in ms.
function normalise(value: string): string {
  const m = /^(-?[\d.]+)(ms|s)$/.exec(value);
  return m ? `${Number(m[1]) * (m[2] === 's' ? 1000 : 1)}ms` : value;
}

function props(dump: StyleDump, key: string): Map<string, string> {
  const id = dump.elements[key];
  const m = new Map<string, string>();
  if (id === undefined) return m;
  for (const line of dump.table[id].split('\n')) {
    const i = line.indexOf(':');
    m.set(line.slice(0, i), normalise(line.slice(i + 1)));
  }
  return m;
}

function diff(beforeDir: string, afterDir: string): number {
  const before = load(beforeDir);
  const after = load(afterDir);
  let problems = 0;
  for (const f of new Set([...before.keys(), ...after.keys()])) {
    const a = before.get(f);
    const b = after.get(f);
    if (!a || !b) {
      console.log(`only in ${a ? 'before' : 'after'}: ${f}`);
      problems++;
      continue;
    }
    for (const key of new Set([...Object.keys(a.elements), ...Object.keys(b.elements)])) {
      const pa = props(a, key);
      const pb = props(b, key);
      if (!pa.size || !pb.size) {
        console.log(`${f}: ${key}: element only in ${pa.size ? 'before' : 'after'}`);
        problems++;
        continue;
      }
      const changed: string[] = [];
      for (const p of new Set([...pa.keys(), ...pb.keys()])) {
        if (pa.get(p) !== pb.get(p)) changed.push(`${p}: ${pa.get(p)} -> ${pb.get(p)}`);
      }
      if (changed.length) {
        console.log(`${f}: ${key}\n  ${changed.join('\n  ')}`);
        problems++;
      }
    }
  }
  console.log(problems ? `${problems} difference(s)` : `no differences (${before.size} files)`);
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

const [cmd, a, b] = process.argv.slice(2);
if (cmd === 'diff' && a && b) process.exit(diff(a, b) ? 1 : 0);
else if (cmd === 'site' && a) await site(a);
else {
  console.error('usage: style-probe.ts diff <beforeDir> <afterDir> | site <outDir>');
  process.exit(2);
}
