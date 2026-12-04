#!/usr/bin/env bun
/**
 * Stratified audit sample of finished inventory (strata: model x slice class).
 *   bun scripts/dedup/audit-sample.ts --seed <base> [--stratum <model:class>...] [--out <file>]
 *   bun scripts/dedup/audit-sample.ts --evaluate    (reads testdata/audit/sample.json)
 * Default sample: 40 generic records, 20 feature-specific, 10 file-none. With `--stratum`, a fresh
 * 8/4/2 sample of just those strata. Pass: 90% ok overall and 85% in every stratum.
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson, seededRandom, shuffled, writeJson } from './config';
import { sliceClass } from './manifest';
import type { FileNoneMarker, InventoryRecord, SliceDoneMarker } from './schema';
import { loadTree } from './validate';

const TARGETS = { generic: 40, specific: 20, 'file-none': 10 };
const PER_STRATUM = { generic: 8, specific: 4, 'file-none': 2 };
const PASS_ALL = 0.9;
const PASS_STRATUM = 0.85;

type Category = keyof typeof TARGETS;

export interface Pick {
  id: string;
  category: Category;
  stratum: string;
  slice: string;
  file: string;
  line: number | null;
}

/** Share `total` over pools proportionally (largest remainder), at least 1 each, capped by size. */
export function allocate(sizes: readonly number[], total: number): number[] {
  const sum = sizes.reduce((a, b) => a + b, 0);
  if (sum === 0) return sizes.map(() => 0);
  const raw = sizes.map((s) => (s / sum) * total);
  const out = raw.map((r, i) => Math.min(sizes[i], Math.max(sizes[i] > 0 ? 1 : 0, Math.floor(r))));
  let left = total - out.reduce((a, b) => a + b, 0);
  const order = raw
    .map((_, i) => i)
    .sort((a, b) => raw[b] - Math.floor(raw[b]) - (raw[a] - Math.floor(raw[a])));
  for (let k = 0; left > 0 && k < order.length * 2; k++) {
    const i = order[k % order.length];
    if (out[i] < sizes[i]) {
      out[i] += 1;
      left -= 1;
    }
  }
  return out;
}

export function collect(tree: string): Map<string, Pick[]> {
  const t = loadTree(tree);
  const pools = new Map<string, Pick[]>();
  for (const s of t.manifest.slices) {
    const path = dataPath(tree, 'inventory', `${s.id}.jsonl`);
    if (!existsSync(path)) continue;
    const rows = readFileSync(path, 'utf8')
      .split('\n')
      .filter((l) => l.trim() !== '')
      .map((l) => JSON.parse(l) as InventoryRecord | FileNoneMarker | SliceDoneMarker);
    const doneRow = rows.find((r): r is SliceDoneMarker => r.kind === 'slice-done');
    const model = doneRow?.model;
    if (!model) continue;
    const stratum = `${model}:${sliceClass(s, t.entries)}`;
    for (const r of rows) {
      if (r.kind === 'slice-done') continue;
      const category: Category =
        r.kind === 'file-none' ? 'file-none' : r.generic ? 'generic' : 'specific';
      const key = `${category}|${stratum}`;
      const list = pools.get(key) ?? [];
      list.push({
        id: r.kind === 'file-none' ? `file-none:${r.file}` : r.id,
        category,
        stratum,
        slice: s.id,
        file: r.file,
        line: r.kind === 'file-none' ? null : r.line,
      });
      pools.set(key, list);
    }
  }
  return pools;
}

export function pickSample(pools: Map<string, Pick[]>, seed: string, only: Set<string>): Pick[] {
  const rand = seededRandom(seed);
  const picks: Pick[] = [];
  for (const category of Object.keys(TARGETS) as Category[]) {
    const keys = [...pools.keys()]
      .filter((k) => k.startsWith(`${category}|`) && (only.size === 0 || only.has(k.split('|')[1])))
      .sort();
    const wanted =
      only.size === 0
        ? allocate(
            keys.map((k) => pools.get(k)?.length ?? 0),
            TARGETS[category],
          )
        : keys.map((k) => Math.min(PER_STRATUM[category], pools.get(k)?.length ?? 0));
    for (const [i, k] of keys.entries()) {
      picks.push(...shuffled(pools.get(k) ?? [], rand).slice(0, wanted[i]));
    }
  }
  return picks;
}

function evaluate(tree: string): number {
  const picks = readJson<Pick[]>(dataPath(tree, 'audit', 'picks.json'));
  const verdicts = new Map(
    readJson<{ id: string; ok: boolean }[]>(dataPath(tree, 'audit', 'sample.json')).map((v) => [
      v.id,
      v.ok,
    ]),
  );
  const strata = new Map<string, { ok: number; n: number; slices: Set<string> }>();
  let ok = 0;
  for (const p of picks) {
    const good = verdicts.get(p.id) === true;
    ok += good ? 1 : 0;
    const s = strata.get(p.stratum) ?? { ok: 0, n: 0, slices: new Set<string>() };
    s.n += 1;
    s.ok += good ? 1 : 0;
    if (!good) s.slices.add(p.slice);
    strata.set(p.stratum, s);
  }
  const overall = picks.length === 0 ? 0 : ok / picks.length;
  let pass = overall >= PASS_ALL;
  console.log(
    `audit: overall ${ok}/${picks.length} (${(overall * 100).toFixed(1)}%), need ${PASS_ALL * 100}%`,
  );
  for (const [name, s] of [...strata].sort()) {
    const rate = s.ok / s.n;
    const bad = rate < PASS_STRATUM;
    pass = pass && !bad;
    console.log(
      `audit: ${name} ${s.ok}/${s.n} (${(rate * 100).toFixed(1)}%)${bad ? ` FAIL, remap slices ${[...s.slices].sort().join(' ')}` : ''}`,
    );
  }
  console.log(pass ? 'audit: pass' : 'audit: fail');
  return pass ? 0 : 1;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      seed: { type: 'string' },
      stratum: { type: 'string', multiple: true },
      out: { type: 'string' },
      evaluate: { type: 'boolean', default: false },
      tree: { type: 'string' },
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  if (o.evaluate) return evaluate(tree);
  if (!o.seed) {
    console.error('audit-sample: pass --seed <base> or --evaluate');
    return 2;
  }
  const picks = pickSample(collect(tree), o.seed, new Set(o.stratum ?? []));
  const out = o.out ? resolve(o.out) : dataPath(tree, 'audit', 'picks.json');
  writeJson(out, picks);
  const count = (c: Category) => picks.filter((p) => p.category === c).length;
  console.log(
    `audit-sample: ${picks.length} picks (generic ${count('generic')}, specific ${count('specific')}, ` +
      `file-none ${count('file-none')}) -> ${out}`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
