#!/usr/bin/env bun
/**
 * UI tests that fail on GPUI today, lower-only. A key is `<file under tests/ui> › <describe
 * titles> › <title>`; `playwright.gpui.config.ts` leaves listed tests out.
 *
 * bun scripts/checks/gpuiPending.ts <report.json> [--update] [--full]
 *
 * `report.json` is Playwright's JSON report of a GPUI run that included the pending tests. A listed
 * test the run did not reach stays listed; `--full` drops it. A new key needs a spec lock row.
 */
import { join } from 'node:path';
import { git, gitOk, ROOT, readJson } from '../dedup/config';
import { type Baseline, type Metrics, raisedMetrics, runRatchet } from './ratchet';
import { LOCK_PATH, newRows, PENDING_PATH, readAt, readWorking, type SpecLock } from './specLock';

export interface ReportSuite {
  title: string;
  suites?: ReportSuite[];
  specs?: { title: string; tests: { status: string }[] }[];
}

export const KEY_SEPARATOR = ' › ';

/** Keys of the report: 1 failing, 0 passing. A skipped test was not reached. */
export function reportMetrics(report: { suites: ReportSuite[] }): Metrics {
  const out: Metrics = {};
  const visit = (suite: ReportSuite, path: string[]): void => {
    for (const spec of suite.specs ?? []) {
      const ran = spec.tests.filter((t) => t.status !== 'skipped');
      if (ran.length === 0) continue;
      const failing = ran.some((t) => t.status !== 'expected');
      const key = [...path, spec.title].join(KEY_SEPARATOR);
      out[key] = failing || out[key] ? 1 : 0;
    }
    for (const child of suite.suites ?? []) visit(child, [...path, child.title]);
  };
  for (const file of report.suites) visit(file, [file.title]);
  return out;
}

/** Listed tests after a run: failures, plus listed ones it did not reach unless `full`. */
export function pendingAfter(listed: Metrics, run: Metrics, full: boolean): Metrics {
  const next: Metrics = {};
  for (const [key, failing] of Object.entries(run)) if (failing) next[key] = 1;
  if (!full) for (const key of Object.keys(listed)) if (!(key in run)) next[key] = 1;
  return next;
}

/** Keys added since the base whose spec file has no new lock row naming the key, or how many
 * keys that file gained (`<n> pending`). */
export function unlistedAdditions(
  base: Metrics,
  working: Metrics,
  rows: readonly { path: string; reason: string }[],
): string[] {
  const added = raisedMetrics(base, working, { strictNew: true });
  const fileOf = (key: string): string => `apps/kira-space/tests/ui/${key.split(KEY_SEPARATOR)[0]}`;
  return added.filter((key) => {
    const count = added.filter((other) => fileOf(other) === fileOf(key)).length;
    const counted = new RegExp(`(^|\\D)${count} pending`);
    return !rows.some(
      (r) => r.path === fileOf(key) && (r.reason.includes(key) || counted.test(r.reason)),
    );
  });
}

/** What the list may not have grown past: the merge base in CI, where `HEAD` is the change
 * itself, else `HEAD`. `undefined` when CI has no merge base to read. */
function baseRef(): string | undefined {
  const target = process.env.GITHUB_BASE_REF;
  if (!target) return 'HEAD';
  if (!gitOk(['merge-base', `origin/${target}`, 'HEAD'])) return undefined;
  return git(['merge-base', `origin/${target}`, 'HEAD']).trim();
}

export function pendingHits(): string[] {
  const working = readWorking<Baseline>(PENDING_PATH);
  if (!working) return [];
  const ref = baseRef();
  if (!ref) return ['no merge base to compare the pending list with: check out with full history'];
  const base = readAt<Baseline>(ref, PENDING_PATH);
  // The first list comes from a run; there is nothing to compare it with.
  if (!base) return [];
  const lock = readWorking<SpecLock>(LOCK_PATH);
  const rows = lock ? newRows(lock, readAt<SpecLock>(ref, LOCK_PATH)) : [];
  return unlistedAdditions(base.metrics, working.metrics, rows).map(
    (key) => `new pending test without a spec lock row naming it: ${key}`,
  );
}

async function main(argv: string[]): Promise<number> {
  const report = argv.find((a) => !a.startsWith('--'));
  if (!report) {
    console.error('usage: gpuiPending.ts <report.json> [--update] [--full]');
    return 2;
  }
  return runRatchet({
    name: 'scripts/checks/gpuiPending.ts',
    baselinePath: join(ROOT, PENDING_PATH),
    measure: async () => {
      const run = reportMetrics(readJson(report));
      const listed = readWorking<Baseline>(PENDING_PATH)?.metrics ?? {};
      return { metrics: pendingAfter(listed, run, argv.includes('--full')) };
    },
  });
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
