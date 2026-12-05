#!/usr/bin/env bun
/**
 * Marginal value of the capability map: which ledger entries deterministic signals alone surface.
 * Usage: bun scripts/dedup/marginal.ts. Reads testdata/{ledger,candidates}.json and signals;
 * writes testdata/p808/c/results.json.
 */
import { readFileSync } from 'node:fs';
import { loadCandidates, readSignals, resolveMember } from './candidates';
import { dataPath, ROOT, writeJson } from './config';
import { hitSet, isGateCluster, objectFamily } from './gate';
import type { LedgerEntry } from './ledger';
import type { Candidate, InventoryRecord, SignalRecord } from './schema';

export const E_LOW = 5506;
export const NO_GO_FLOOR = 2251;
export const MAP_ONLY_SHARE = NO_GO_FLOOR / E_LOW;
export const MIN_CLUSTERS = 5;
export const MIN_FAMILIES = 2;

export type MarginalClass = 'det-found' | 'map-only' | 'neither';

const DUP_SIGNAL = /^(?:jscpd|dupl|codegraph|families|uiaudit)/;

/** Det-found: one signal group resolves to 2+ distinct members (2+ files, or any when 1 file). */
export function classify(c: Candidate, signals: readonly SignalRecord[]): MarginalClass {
  const byFile = new Map<string, InventoryRecord[]>();
  for (const m of c.members) {
    const rec = { id: m.id, file: m.file, line: m.line, end: m.end } as InventoryRecord;
    byFile.set(m.file, [...(byFile.get(m.file) ?? []), rec]);
  }
  const files = byFile.size;
  for (const s of signals) {
    if (!DUP_SIGNAL.test(s.source)) continue;
    const hit = new Map<string, string>();
    for (const sm of s.members) for (const r of resolveMember(byFile, sm)) hit.set(r.id, r.file);
    if (hit.size >= 2 && (new Set(hit.values()).size >= 2 || files === 1)) return 'det-found';
  }
  return c.sources.includes('inventory') ? 'map-only' : 'neither';
}

interface Tally {
  count: number;
  netLoc: number;
}
const add = (t: Tally, e: LedgerEntry) => {
  t.count += 1;
  t.netLoc += e.netLoc;
};

function main(): number {
  const candidates = loadCandidates();
  const byId = new Map(candidates.map((c) => [c.id, c]));
  const ledger = (
    JSON.parse(readFileSync(dataPath(ROOT, 'ledger.json'), 'utf8')) as { entries: LedgerEntry[] }
  ).entries;
  const signals = readSignals(ROOT);
  const classes: MarginalClass[] = ['det-found', 'map-only', 'neither'];
  const zero = () =>
    Object.fromEntries(classes.map((k) => [k, { count: 0, netLoc: 0 }])) as Record<
      MarginalClass,
      Tally
    >;
  const confirmed = zero();
  const all = zero();
  const byDecision: Record<string, Record<MarginalClass, Tally>> = {};
  const mapOnlyConfirmed: { id: string; netLoc: number; family: string | null }[] = [];
  const rate = { map: { n: 0, confirmed: 0 }, signal: { n: 0, confirmed: 0 } };
  for (const e of ledger) {
    const c = byId.get(e.candidate);
    if (!c) throw new Error(`ledger entry ${e.candidate} not in candidates.json`);
    const k = classify(c, signals);
    add(all[k], e);
    const d = e.decision ?? (e.exempt ? 'exempt' : 'open');
    byDecision[d] ??= zero();
    add(byDecision[d][k], e);
    const side = c.sources.includes('inventory') ? rate.map : rate.signal;
    side.n += 1;
    const ok = isGateCluster(e);
    if (ok) {
      side.confirmed += 1;
      add(confirmed[k], e);
      if (k === 'map-only')
        mapOnlyConfirmed.push({
          id: e.candidate,
          netLoc: e.netLoc,
          family: c.type === 'family' ? (c.family ?? null) : objectFamily(c.capability),
        });
    }
  }
  const total = classes.reduce((n, k) => n + confirmed[k].netLoc, 0);
  const sM = confirmed['map-only'].netLoc / total;
  const families = hitSet(mapOnlyConfirmed.map((m) => byId.get(m.id) as Candidate));
  const pass =
    sM * E_LOW >= NO_GO_FLOOR &&
    mapOnlyConfirmed.length >= MIN_CLUSTERS &&
    families.length >= MIN_FAMILIES;
  const results = {
    confirmed,
    all,
    byDecision,
    totalConfirmedNetLoc: total,
    confirmRate: {
      mapSourced: { ...rate.map, rate: rate.map.confirmed / rate.map.n },
      signalSourced: { ...rate.signal, rate: rate.signal.confirmed / rate.signal.n },
    },
    sM,
    sMTimesELow: sM * E_LOW,
    thresholds: {
      sM: MAP_ONLY_SHARE,
      floor: NO_GO_FLOOR,
      clusters: MIN_CLUSTERS,
      families: MIN_FAMILIES,
    },
    mapOnlyConfirmed,
    families,
    verdict: pass ? 'PASS' : 'FAIL',
  };
  writeJson(dataPath(ROOT, 'p808', 'c', 'results.json'), results);
  console.log(
    `marginal: ${results.verdict}, s_m ${sM.toFixed(3)} (need ${MAP_ONLY_SHARE.toFixed(3)}), ` +
      `map-only confirmed ${mapOnlyConfirmed.length} in ${families.length} families; ` +
      classes.map((k) => `${k} ${confirmed[k].count}/${confirmed[k].netLoc}`).join(' '),
  );
  return 0;
}

if (import.meta.main) process.exit(main());
