#!/usr/bin/env bun
/**
 * Deterministic adjudicator-precision sample: 15 confirmed, 15 not-duplicate, 10 keep, ordered by
 * sha1(base + id), dealt into 8 batches of 5. Usage: bun scripts/dedup/adjsample.ts
 * Writes testdata/p808/f/sample.json and adds the label units to testdata/p808/units.json.
 */
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dataPath, ROOT, readJson, STREAMS, writeJson } from './config';
import { isGateCluster } from './gate';
import type { LedgerEntry } from './ledger';

export const SAMPLE_BASE = '4eb229a96';
const STRATA = [
  { name: 'confirmed', take: 15, pick: isGateCluster },
  { name: 'not-duplicate', take: 15, pick: (e: LedgerEntry) => e.decision === 'not-duplicate' },
  { name: 'keep', take: 10, pick: (e: LedgerEntry) => e.decision === 'keep' },
] as const;
const BATCHES = 8;

const rank = (id: string) => createHash('sha1').update(`${SAMPLE_BASE}${id}`).digest('hex');

function main(): number {
  const ledger = readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries;
  const picked = STRATA.map((s) => ({
    stratum: s.name,
    ids: ledger
      .filter((e) => s.pick(e) && (s.name === 'confirmed' || !isGateCluster(e)))
      .map((e) => e.candidate)
      .sort((a, b) => (rank(a) < rank(b) ? -1 : 1))
      .slice(0, s.take),
  }));
  const batches = Array.from({ length: BATCHES }, (_, i) => ({
    batch: `F${i + 1}`,
    candidates: [] as string[],
  }));
  picked
    .flatMap((p) => p.ids)
    .forEach((id, i) => {
      batches[i % BATCHES].candidates.push(id);
    });
  const strataOf = Object.fromEntries(picked.flatMap((p) => p.ids.map((id) => [id, p.stratum])));
  writeJson(dataPath(ROOT, 'p808', 'f', 'sample.json'), {
    base: SAMPLE_BASE,
    strata: strataOf,
    batches,
  });
  const unitsPath = dataPath(ROOT, 'p808', 'units.json');
  const units = (existsSync(unitsPath) ? readJson<{ exp: string }[]>(unitsPath) : []).filter(
    (u) => u.exp !== 'f',
  );
  const next = batches.map((b, i) => ({
    unit: `f:${b.batch}`,
    exp: 'f',
    stream: STREAMS[i % STREAMS.length],
    paths: [`scripts/dedup/testdata/p808/f/labels/${b.batch}.json`],
    steps: ['f'],
  }));
  writeJson(unitsPath, [...units, ...next]);
  console.log(
    `adjsample: ${picked.map((p) => `${p.stratum} ${p.ids.length}`).join(', ')}; ${BATCHES} batches`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
