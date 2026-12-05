#!/usr/bin/env bun
/**
 * Adjudicator precision (f): refute units, score, owner spot-check list.
 *   bun scripts/dedup/fscore.ts --plan-refute   adds refute units for batches with a disagreement
 *   bun scripts/dedup/fscore.ts --score         writes f/results.json and f/spotcheck.json
 * Actionable of the ledger side: the sampled `confirmed` stratum. Final label: the position the
 * refuter holds; `neither` leaves the candidate unresolved, which counts as a disagreement.
 */
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { kappa } from './calibrate';
import { loadCandidates } from './candidates';
import { dataPath, ROOT, readJson, writeJson } from './config';
import type { LedgerEntry } from './ledger';
import { p808, rel, upsertUnits } from './p808common';
import { checkUnitFile } from './p808validate';
import type { Candidate } from './schema';

export interface Label {
  candidate: string;
  decision: string;
  actionable: boolean;
  reason: string;
  evidence: string[];
}
interface Holds {
  candidate: string;
  holds: 'X' | 'Y' | 'neither';
  why: string;
}
interface Sample {
  base: string;
  strata: Record<string, string>;
  batches: { batch: string; candidates: string[] }[];
}

const readIf = <T>(path: string): T[] => (existsSync(path) ? readJson<T[]>(path) : []);
export const labelsOf = (batch: string): Label[] =>
  readIf<Label>(p808('f', 'labels', `${batch}.json`));
const refutesOf = (batch: string): Holds[] => readIf<Holds>(p808('f', 'refute', `${batch}.json`));

const range = (m: Candidate['members'][number]) => `${m.file}:${m.line}-${m.end}`;

/** Seeded order: true when the ledger side is position X for this candidate. */
export const ledgerIsX = (batch: string, id: string): boolean =>
  Number.parseInt(createHash('sha1').update(`${batch}:${id}`).digest('hex')[0], 16) % 2 === 0;

export interface Position {
  decision: string;
  actionable: boolean;
  reason: string;
  evidence: string[];
}

/** Both positions of a disagreeing candidate, labelled X and Y in seeded order. */
export function positions(
  batch: string,
  id: string,
  entry: LedgerEntry,
  cand: Candidate,
  label: Label,
  confirmed: boolean,
): { X: Position; Y: Position } {
  const ledger: Position = {
    decision: String(entry.decision),
    actionable: confirmed,
    reason: entry.reason,
    evidence: [...cand.members.map(range), ...(entry.behaviorDiffs ?? []).map((d) => d.diff)],
  };
  const mine: Position = {
    decision: label.decision,
    actionable: label.actionable,
    reason: label.reason,
    evidence: label.evidence,
  };
  return ledgerIsX(batch, id) ? { X: ledger, Y: mine } : { X: mine, Y: ledger };
}

function load() {
  const sample = readJson<Sample>(p808('f', 'sample.json'));
  const ledger = new Map(
    readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries.map((e) => [
      e.candidate,
      e,
    ]),
  );
  const cands = new Map(loadCandidates().map((c) => [c.id, c]));
  return { sample, ledger, cands };
}

export function disagreeing(batch: string, sample: Sample): string[] {
  const labels = new Map(labelsOf(batch).map((l) => [l.candidate, l]));
  return (sample.batches.find((b) => b.batch === batch)?.candidates ?? []).filter(
    (id) => labels.get(id) && labels.get(id)?.actionable !== (sample.strata[id] === 'confirmed'),
  );
}

function planRefute(): number {
  const { sample } = load();
  const need = sample.batches.filter((b) => disagreeing(b.batch, sample).length > 0);
  upsertUnits(
    'f',
    need.map((b) => ({
      unit: `f:${b.batch}:refute`,
      paths: [rel('f', 'refute', `${b.batch}.json`)],
      model: 'opus',
      step: 'frefute',
    })),
  );
  console.log(`fscore: refute units for ${need.map((b) => b.batch).join(', ') || 'no batch'}`);
  return 0;
}

const round3 = (v: number) => Math.round(v * 1000) / 1000;

function score(): number {
  const { sample, ledger, cands } = load();
  const rows: {
    id: string;
    stratum: string;
    ledger: boolean;
    label: Label;
    holds: Holds | null;
    final: boolean | null;
  }[] = [];
  const problems: string[] = [];
  for (const b of sample.batches) {
    const labels = new Map(labelsOf(b.batch).map((l) => [l.candidate, l]));
    const holds = new Map(refutesOf(b.batch).map((h) => [h.candidate, h]));
    const bad = checkUnitFile('f', p808('f', 'labels', `${b.batch}.json`), b.candidates);
    if (bad.length > 0) problems.push(`labels ${b.batch}: ${bad.join('; ')}`);
    for (const id of b.candidates) {
      const label = labels.get(id);
      if (!label) continue;
      const stratum = sample.strata[id];
      const ledgerSays = stratum === 'confirmed';
      const h = holds.get(id) ?? null;
      let final: boolean | null = label.actionable;
      if (label.actionable !== ledgerSays) {
        if (!h) problems.push(`refute ${b.batch}: no entry for ${id}`);
        final =
          !h || h.holds === 'neither'
            ? null
            : (h.holds === 'X') === ledgerIsX(b.batch, id)
              ? ledgerSays
              : label.actionable;
      }
      rows.push({ id, stratum, ledger: ledgerSays, label, holds: h, final });
    }
  }
  if (problems.length > 0 || rows.length !== 40) {
    console.error(`fscore: incomplete (${rows.length} of 40 labelled)\n${problems.join('\n')}`);
    return 1;
  }
  const conf = rows.filter((r) => r.stratum === 'confirmed');
  const rej = rows.filter((r) => r.stratum !== 'confirmed');
  const precision = conf.filter((r) => r.final === true).length;
  const agree = rej.filter((r) => r.final === false).length;
  const disagreements = rows.filter((r) => r.label.actionable !== r.ledger);
  const results = {
    sample: {
      confirmed: conf.length,
      notDuplicate: rows.filter((r) => r.stratum === 'not-duplicate').length,
      keep: rows.filter((r) => r.stratum === 'keep').length,
    },
    rawAgreement: round3(rows.filter((r) => r.label.actionable === r.ledger).length / rows.length),
    kappa: round3(kappa(rows.map((r) => [r.label.actionable, r.ledger]))),
    disagreements: disagreements.length,
    refute: {
      X: disagreements.filter((r) => r.holds?.holds === 'X').length,
      Y: disagreements.filter((r) => r.holds?.holds === 'Y').length,
      neither: disagreements.filter((r) => r.holds?.holds === 'neither').length,
      ledgerUpheld: disagreements.filter((r) => r.final === r.ledger).length,
      labellerUpheld: disagreements.filter((r) => r.final === r.label.actionable).length,
    },
    confirmedPrecision: {
      n: precision,
      of: conf.length,
      share: round3(precision / conf.length),
      threshold: 0.8,
    },
    rejectedAgreement: {
      n: agree,
      of: rej.length,
      share: round3(agree / rej.length),
      threshold: 0.85,
    },
    verdict: precision / conf.length >= 0.8 && agree / rej.length >= 0.85 ? 'PASS' : 'FAIL',
  };
  writeJson(p808('f', 'results.json'), results);
  const conf2 = (r: (typeof rows)[number]) => ledger.get(r.id)?.confidence ?? 0;
  const byConf = (a: (typeof rows)[number], b: (typeof rows)[number]) =>
    conf2(a) - conf2(b) || (a.id < b.id ? -1 : 1);
  const unsettled = (r: (typeof rows)[number]) => r.final !== r.ledger;
  const ordered = [
    ...rows.filter(unsettled).sort(byConf),
    ...conf.filter((r) => !unsettled(r)).sort(byConf),
    ...rej.filter((r) => !unsettled(r)).sort(byConf),
  ].slice(0, 15);
  const list = ordered.map((r) => {
    const e = ledger.get(r.id);
    const members = (cands.get(r.id)?.members ?? []).map(range);
    return {
      id: r.id,
      members,
      ledger: { decision: e?.decision, confidence: e?.confidence },
      labeller: { decision: r.label.decision, actionable: r.label.actionable },
      refute: r.holds ? r.holds.holds : null,
      question: r.ledger
        ? `Should these ${members.length} members be merged, deleted or replaced by a library (ledger says ${e?.decision})? yes/no`
        : `Is leaving these ${members.length} members as they are right (ledger says ${e?.decision})? yes/no`,
    };
  });
  writeJson(p808('f', 'spotcheck.json'), list);
  console.log(
    `fscore: ${results.verdict}, precision ${precision}/${conf.length}, rejected agreement ${agree}/${rej.length}, kappa ${results.kappa}, spot-check ${list.length}`,
  );
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      'plan-refute': { type: 'boolean', default: false },
      score: { type: 'boolean', default: false },
    },
  });
  if (o['plan-refute']) return planRefute();
  if (o.score) return score();
  console.error('usage: fscore.ts --plan-refute | --score');
  return 2;
}

if (import.meta.main) process.exit(main());
