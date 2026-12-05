#!/usr/bin/env bun
/**
 * Final verdict per candidate from adjudication and refutation, ranked by priority.
 * Usage: bun scripts/dedup/ledger.ts [--allow-missing]
 * Writes testdata/ledger.json and the ranked markdown table in the chapter's plans directory.
 */
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, PLANS_DIR, ROOT, readJson, TOOL_DIR, writeJson } from './config';
import { type Exemption, loadExemptions } from './exempt';
import type {
  AdjudicateEntry,
  Candidate,
  DecisionKind,
  Guard,
  RefuteEntry,
  Risk,
  Shard,
} from './schema';

export interface LedgerEntry {
  candidate: string;
  type: Candidate['type'];
  capability: string | null;
  members: number;
  files: number;
  exempt: string | null;
  decision: DecisionKind | null;
  byDesign: boolean;
  reason: string;
  behaviorDiffs: AdjudicateEntry['behaviorDiffs'];
  design: AdjudicateEntry['design'] | null;
  touches: AdjudicateEntry['touches'] | null;
  netLoc: number;
  risk: Risk | null;
  riskWhy: string;
  confidence: number;
  guard?: Guard;
  refute: { outcome: RefuteEntry['outcome']; points: string[] } | null;
  priority: number;
}

const RISK_FACTOR: Record<Risk, number> = { low: 1, med: 0.5, high: 0.2 };
const RANKED: readonly DecisionKind[] = ['merge', 'merge-partial', 'delete', 'use-library'];

export function priorityOf(
  decision: DecisionKind | null,
  netLoc: number,
  confidence: number,
  risk: Risk | null,
): number {
  if (!decision || !risk || !RANKED.includes(decision)) return 0;
  return Math.round(netLoc * confidence * RISK_FACTOR[risk] * 100) / 100;
}

/** Refuted means keep; weakened takes the refuter's overrides. */
export function finalVerdict(
  c: Candidate,
  adj: AdjudicateEntry | undefined,
  ref: RefuteEntry | undefined,
): LedgerEntry {
  const base = {
    candidate: c.id,
    type: c.type,
    capability: c.capability,
    members: c.members.length,
    files: new Set(c.members.map((m) => m.file)).size,
    exempt: c.exempt,
  };
  if (!adj) {
    return {
      ...base,
      decision: null,
      byDesign: false,
      reason: '',
      behaviorDiffs: [],
      design: null,
      touches: null,
      netLoc: 0,
      risk: null,
      riskWhy: '',
      confidence: 0,
      refute: null,
      priority: 0,
    };
  }
  const weakened = ref?.outcome === 'weakened' ? ref : undefined;
  const decision: DecisionKind = ref?.outcome === 'refuted' ? 'keep' : adj.decision;
  const netLoc = weakened?.netLoc ?? adj.netLoc;
  const risk = weakened?.risk ?? adj.risk;
  const confidence = weakened?.confidence ?? adj.confidence;
  return {
    ...base,
    decision,
    byDesign: adj.byDesign,
    reason: adj.reason,
    behaviorDiffs: adj.behaviorDiffs,
    design: adj.design,
    touches: adj.touches,
    netLoc,
    risk,
    riskWhy: adj.riskWhy,
    confidence,
    ...(adj.guard ? { guard: adj.guard } : {}),
    refute: ref ? { outcome: ref.outcome, points: [ref.points].flat() } : null,
    priority: priorityOf(decision, netLoc, confidence, risk),
  };
}

export function loadVerdicts(tree: string = ROOT): {
  adjudicate: Map<string, AdjudicateEntry>;
  refute: Map<string, RefuteEntry>;
} {
  const adjudicate = new Map<string, AdjudicateEntry>();
  const refute = new Map<string, RefuteEntry>();
  const shardsPath = dataPath(tree, 'shards.json');
  if (!existsSync(shardsPath)) return { adjudicate, refute };
  for (const s of readJson<{ shards: Shard[] }>(shardsPath).shards) {
    for (const [kind, into] of [
      ['adjudicate', adjudicate],
      ['refute', refute],
    ] as const) {
      const path = dataPath(tree, 'verdicts', `${s.id}.${kind}.json`);
      if (!existsSync(path)) continue;
      for (const e of readJson<{ candidate: string }[]>(path)) {
        (into as Map<string, unknown>).set(e.candidate, e);
      }
    }
  }
  return { adjudicate, refute };
}

/** `E-` entries for `byDesign` keeps the refuter left standing, once per id. */
export function byDesignExemptions(
  entries: readonly LedgerEntry[],
  candidates: readonly Candidate[],
  existing: readonly Exemption[],
): Exemption[] {
  const have = new Set(existing.map((e) => e.id));
  const byId = new Map(candidates.map((c) => [c.id, c]));
  const out: Exemption[] = [];
  for (const e of entries) {
    const id = `E-${e.candidate}`;
    const c = byId.get(e.candidate);
    if (!c || have.has(id) || e.decision !== 'keep' || !e.byDesign) continue;
    if (e.refute?.outcome === 'refuted') continue;
    out.push({ id, kind: 'candidate', members: c.members.map((m) => m.id), reason: e.reason });
    have.add(id);
  }
  return out;
}

const cell = (s: string) => s.replace(/\|/g, '/');

export function renderLedger(entries: readonly LedgerEntry[]): string {
  const judged = entries.filter((e) => e.decision !== null);
  const count = (key: (e: LedgerEntry) => string) => {
    const m = new Map<string, number>();
    for (const e of entries) m.set(key(e), (m.get(key(e)) ?? 0) + 1);
    return [...m].sort(([a], [b]) => (a < b ? -1 : 1));
  };
  const risk = new Map<string, number>();
  for (const e of judged) {
    if (e.risk && RANKED.includes(e.decision as DecisionKind)) {
      risk.set(e.risk, (risk.get(e.risk) ?? 0) + e.netLoc);
    }
  }
  const out = [
    '# P807 ledger',
    '',
    `${entries.length} candidates, ${judged.length} adjudicated, ${entries.filter((e) => e.exempt).length} exempt.`,
    '',
    `By type: ${count((e) => e.type)
      .map(([k, n]) => `${k} ${n}`)
      .join(', ')}.`,
    '',
    `By decision: ${count((e) => e.decision ?? (e.exempt ? 'exempt' : 'open'))
      .map(([k, n]) => `${k} ${n}`)
      .join(', ')}.`,
    '',
    `Net LOC by risk (merge, merge-partial, delete, use-library): ${['low', 'med', 'high'].map((r) => `${r} ${risk.get(r) ?? 0}`).join(', ')}.`,
    '',
    '| id | type | capability | members | decision | netLoc | risk | confidence | refute |',
    '|----|------|------------|---------|----------|--------|------|------------|--------|',
  ];
  const ranked = [...judged].sort(
    (a, b) => b.priority - a.priority || (a.candidate < b.candidate ? -1 : 1),
  );
  for (const e of ranked) {
    out.push(
      `| ${e.candidate} | ${e.type} | ${e.capability ?? '-'} | ${e.members} (${e.files} files) | ${e.decision} | ${e.netLoc} | ${e.risk} | ${e.confidence} | ${cell(e.refute?.outcome ?? '-')} |`,
    );
  }
  return `${out.join('\n')}\n`;
}

function main(): number {
  const { values: o } = parseArgs({
    options: { 'allow-missing': { type: 'boolean', default: false } },
  });
  const candidates = loadCandidates();
  const { adjudicate, refute } = loadVerdicts();
  const entries = candidates.map((c) =>
    finalVerdict(c, c.exempt ? undefined : adjudicate.get(c.id), refute.get(c.id)),
  );
  const missing = entries.filter((e) => e.decision === null && !e.exempt);
  if (missing.length > 0 && !o['allow-missing']) {
    console.error(
      `ledger: ${missing.length} candidates without a verdict, first ${missing[0].candidate}`,
    );
    return 1;
  }
  entries.sort((a, b) => b.priority - a.priority || (a.candidate < b.candidate ? -1 : 1));
  const existing = loadExemptions();
  const added = byDesignExemptions(entries, candidates, existing);
  if (added.length > 0) writeJson(join(TOOL_DIR, 'exemptions.json'), [...existing, ...added]);
  writeJson(dataPath(ROOT, 'ledger.json'), { entries });
  mkdirSync(PLANS_DIR, { recursive: true });
  writeFileSync(join(PLANS_DIR, 'P807-ledger.md'), renderLedger(entries));
  console.log(
    `ledger: ${entries.length} entries (${missing.length} open), ${added.length} exemptions added`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
