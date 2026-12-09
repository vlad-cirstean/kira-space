/**
 * Lower-only baseline core shared by `lint:dup` (scripts/dedup/) and the codebase checks
 * (scripts/checks/). Metrics are `Record<string, number>`; a set is a map of keys to 1. Keys never
 * hold line numbers, so unrelated edits do not churn a baseline.
 */
import { existsSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { git, readJson, writeJson } from '../dedup/config';

export type Metrics = Record<string, number>;

export interface Baseline {
  base: string;
  metrics: Metrics;
}

export interface RatchetOpts {
  /** A key missing from the baseline counts as 0, so a new violation fails at once. */
  strictNew?: boolean;
}

/** Metrics measured above their baseline; without `strictNew`, an unbaselined metric is skipped. */
export function raisedMetrics(
  baseline: Metrics,
  measured: Metrics,
  opts: RatchetOpts = {},
): string[] {
  return Object.keys(measured)
    .filter((k) => (k in baseline || opts.strictNew) && measured[k] > (baseline[k] ?? 0))
    .sort();
}

/**
 * Baseline with each metric lowered to its measured value; `refused` lists raises. With
 * `strictNew`, a baseline key no longer measured is dropped (fixed), and a new key is a raise.
 */
export function lowerBaseline(
  baseline: Metrics,
  measured: Metrics,
  opts: RatchetOpts = {},
): { next: Metrics; refused: string[]; changed: boolean } {
  const next: Metrics = { ...baseline };
  const refused = raisedMetrics(baseline, measured, opts);
  let changed = false;
  for (const [k, v] of Object.entries(measured)) {
    if (opts.strictNew ? k in baseline && v < baseline[k] : !(k in baseline) || v < baseline[k]) {
      next[k] = v;
      changed = true;
    }
  }
  if (opts.strictNew) {
    for (const k of Object.keys(baseline)) {
      if (!(k in measured)) {
        delete next[k];
        changed = true;
      }
    }
  }
  return {
    next: Object.fromEntries(Object.entries(next).sort(([a], [b]) => (a < b ? -1 : 1))),
    refused,
    changed,
  };
}

export interface RatchetSpec {
  /** Script name for messages, e.g. `lint:skips`. */
  name: string;
  baselinePath: string;
  /** Current metrics plus optional detail lines per key, shown for failing keys. */
  measure: () => Promise<{ metrics: Metrics; detail?: (key: string) => string[]; info?: string[] }>;
}

const SHOWN = 40;

/** Runs a strict-new ratchet check: `--update` lowers the baseline, otherwise compares. */
export async function runRatchet(spec: RatchetSpec): Promise<number> {
  const { values: o } = parseArgs({
    options: { update: { type: 'boolean', default: false } },
    allowPositionals: true,
    strict: false,
  });
  const started = Date.now();
  const m = await spec.measure();
  const seconds = ((Date.now() - started) / 1000).toFixed(1);
  const stored = existsSync(spec.baselinePath) ? readJson<Baseline>(spec.baselinePath) : null;
  const baseline = stored?.metrics ?? {};
  const fail = (keys: string[]) => {
    for (const k of keys) {
      console.error(`${spec.name}: ${k} is ${m.metrics[k]}, baseline ${baseline[k] ?? 0}`);
      for (const line of (m.detail?.(k) ?? []).slice(0, SHOWN)) console.error(`    ${line}`);
    }
  };
  for (const line of m.info ?? []) console.log(`${spec.name}: ${line}`);

  if (o.update) {
    // First write has nothing to lower from: adopt the measure as is.
    const first = !stored;
    const r = lowerBaseline(first ? {} : baseline, m.metrics, { strictNew: !first });
    if (r.refused.length > 0) {
      fail(r.refused);
      console.error(`${spec.name}: refuse to raise a baseline value`);
      return 1;
    }
    if (r.changed || first) {
      writeJson(spec.baselinePath, { base: git(['rev-parse', 'HEAD']).trim(), metrics: r.next });
      console.log(`${spec.name}: baseline written (${seconds}s)`);
    } else console.log(`${spec.name}: nothing lower (${seconds}s)`);
    return 0;
  }

  if (!stored) {
    console.error(`${spec.name}: no baseline, run \`bun run ${spec.name} --update\``);
    return 1;
  }
  const raised = raisedMetrics(baseline, m.metrics, { strictNew: true });
  if (raised.length > 0) {
    fail(raised);
    return 1;
  }
  const lower = Object.keys(baseline).some((k) => (m.metrics[k] ?? 0) < baseline[k]);
  console.log(`${spec.name}: within baseline (${seconds}s)`);
  if (lower) console.log(`lower baseline: bun run ${spec.name} --update`);
  return 0;
}
