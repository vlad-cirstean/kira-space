#!/usr/bin/env bun
/**
 * (e) refresh token cost.
 *   bun scripts/dedup/refresh.ts --plan                         seeded sample of 60 units, two
 * units e:refresh-{sonnet,opus}
 *   bun scripts/dedup/refresh.ts --ingest                       validate both outputs, write
 * e/refresh.json
 * Per-entry tokens = agent fresh tokens (usage log) / 60. Refresh per week = stale mean per commit
 * x commits per week x per-entry tokens of the model the (b) result picks (Opus when (b) is not
 * PASS).
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { ROOT, readJson, seededRandom, shuffled, writeJson } from './config';
import { BASE_SHA, p808, rel, upsertUnits } from './p808common';
import { readSpend } from './usage';

const SIZE = 60;
const MODELS = ['sonnet', 'opus'] as const;
type Sample = { id: string; file: string; line: number; end: number }[];

const samplePath = () => p808('e', 'refresh-sample.json');
const outRel = (m: string) => rel('e', `refresh-${m}.jsonl`);

function readJsonl(path: string): { id?: string }[] {
  return readFileSync(path, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l));
}

function plan(): number {
  const dir = join(ROOT, 'scripts/dedup/testdata/calibration/opus');
  const units: Sample = [];
  for (const f of existsSync(dir) ? readdirSync(dir) : []) {
    if (!f.endsWith('.jsonl')) continue;
    for (const r of readJsonl(join(dir, f)) as (Sample[number] & { kind?: string })[])
      if (r.id && r.kind !== 'slice-done' && r.kind !== 'file-none' && r.end - r.line >= 3)
        units.push({ id: r.id, file: r.file, line: r.line, end: r.end });
  }
  const picked = shuffled(units, seededRandom(`${BASE_SHA}:e`)).slice(0, SIZE);
  writeJson(samplePath(), picked);
  upsertUnits(
    'e',
    MODELS.map((m) => ({ unit: `e:refresh-${m}`, paths: [outRel(m)], model: m })),
  );
  console.log(`refresh: ${picked.length} units, 2 refresh units`);
  return 0;
}

function ingest(): number {
  const sample = readJson<Sample>(samplePath());
  const want = new Set(sample.map((s) => s.id));
  const spend = readSpend();
  const per: Record<string, { perEntry: number }> = {};
  for (const m of MODELS) {
    const path = join(ROOT, outRel(m));
    const got = existsSync(path) ? new Set(readJsonl(path).map((r) => r.id)) : new Set();
    const missing = [...want].filter((id) => !got.has(id));
    if (missing.length > 0) {
      console.error(`refresh: ${m} misses ${missing.length} unit(s), first ${missing[0]}`);
      return 1;
    }
    const fresh = spend
      .filter((s) => s.exp === 'e' && s.unit === `e:refresh-${m}` && !s.discarded)
      .reduce((a, s) => a + s.fresh, 0);
    if (fresh === 0) {
      console.error(`refresh: no usage logged for e:refresh-${m}`);
      return 1;
    }
    per[m] = { perEntry: fresh / SIZE };
  }
  const e = readJson<{ staleMean: number; commitsPerWeek: number }>(p808('e', 'results.json'));
  const bPath = p808('b', 'results.json');
  const sonnet = existsSync(bPath) && readJson<{ verdict: string }>(bPath).verdict === 'PASS';
  const model = sonnet ? 'sonnet' : 'opus';
  writeJson(p808('e', 'refresh.json'), {
    sonnet: per.sonnet,
    opus: per.opus,
    model,
    refreshFreshPerWeek: e.staleMean * e.commitsPerWeek * per[model].perEntry,
  });
  console.log(`refresh: ${model} ${Math.round(per[model].perEntry)} fresh per entry`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: { plan: { type: 'boolean' }, ingest: { type: 'boolean' } },
  });
  if (o.plan) return plan();
  if (o.ingest) return ingest();
  console.error('usage: refresh.ts --plan | --ingest');
  return 2;
}

if (import.meta.main) process.exit(main());
