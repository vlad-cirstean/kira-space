#!/usr/bin/env bun
/**
 * JS vulnerability audit. Usage: bun run audit:js [--update]
 * `bun audit --json` over the whole lockfile (all workspaces). Needs network (npm advisory
 * endpoint). Key `<GHSA id>:<package>`. Critical and high ratchet; moderate and low print as
 * `report:` lines and never fail.
 */
import { join } from 'node:path';
import { ROOT, runCmd } from '../dedup/config';
import { type Metrics, runRatchet } from './ratchet';

interface Advisory {
  id: number | string;
  url: string;
  title: string;
  severity: string;
  vulnerable_versions: string;
}

// An unknown severity label counts as blocking: fail safe.
const REPORT_ONLY = new Set(['moderate', 'low']);

/** Package name to advisories, as `bun audit --json` prints them. */
type Report = Record<string, Advisory[]>;

export function advisoryKey(pkg: string, a: Advisory): string {
  const ghsa = /GHSA-[\w-]+/.exec(a.url)?.[0] ?? String(a.id);
  return `${ghsa}:${pkg}`;
}

async function measure() {
  // Exit 1 means advisories were found: data, not failure. Network or tool errors exit differently
  // or print no JSON, which fails the parse below.
  const out = await runCmd(['bun', 'audit', '--json'], ROOT, { okCodes: [1] });
  const report = JSON.parse(out) as Report;
  const metrics: Metrics = {};
  const text = new Map<string, string>();
  const reports: string[] = [];
  for (const [pkg, list] of Object.entries(report)) {
    for (const a of list) {
      const key = advisoryKey(pkg, a);
      if (REPORT_ONLY.has(a.severity)) {
        reports.push(`report: ${a.severity} ${key} ${a.title} (${a.vulnerable_versions}) ${a.url}`);
        continue;
      }
      metrics[key] = 1;
      text.set(key, `${a.severity}: ${a.title} (${a.vulnerable_versions}) ${a.url}`);
    }
  }
  const bySeverity: Record<string, number> = {};
  for (const a of Object.values(report).flat()) {
    bySeverity[a.severity] = (bySeverity[a.severity] ?? 0) + 1;
  }
  return {
    metrics,
    info: [
      `${Object.keys(metrics).length} blocking advisories; ${Object.keys(report).length} packages ${JSON.stringify(bySeverity)}`,
      ...reports,
    ],
    detail: (k: string) => [text.get(k) ?? ''],
  };
}

if (import.meta.main) {
  process.exit(
    await runRatchet({
      name: 'audit:js',
      baselinePath: join(ROOT, 'scripts', 'checks', 'baselines', 'jsaudit.json'),
      measure,
    }),
  );
}
