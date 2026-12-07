#!/usr/bin/env bun
/**
 * Proposed follow-up phases from the ledger.
 * Usage: bun scripts/dedup/followups.ts
 * Writes testdata/followups.json and replaces the follow-up section of the audit plan.
 */
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { areaOfDir, dataPath, PLANS_DIR, ROOT, readJson, writeJson } from './config';
import type { LedgerEntry } from './ledger';
import type { Risk } from './schema';

export const MIN_PHASE_LOC = 150;
export const MAX_PHASE_LOC = 1500;
export const MAX_PHASE_FILES = 30;
const SRC_DEPTH = 3;
const RISK_RANK: Record<Risk, number> = { low: 0, med: 1, high: 2 };
const HEADING = '## Proposed follow-up phases';
const SECTION = new RegExp(`^${HEADING}$`, 'm');
const NEXT_HEADING = /\n## /;
const CLEANUP_DIRS =
  'scripts/dedup/testdata/{inventory,skeleton,calibration,reduce,signals,verdicts,sweep,gate}';

export interface Phase {
  order: number;
  title: string;
  candidates: string[];
  netLoc: number;
  priority: number;
  risk: Risk;
  files: string[];
  tests: string[];
  guards: string[];
}

const PATH_TOKEN = /[\w@.-]+(?:\/[\w@.-]+)+/;

/** Go package dir, or a TS package source dir cut after the first 3 directories under `src/`. */
export function ownerOf(entry: LedgerEntry): string {
  const hit = PATH_TOKEN.exec(entry.design?.location ?? '')?.[0] ?? entry.touches?.files[0] ?? '';
  if (hit === '') return 'unplaced';
  const parts = hit.split('/');
  const dirs = /\.\w+$/.test(parts[parts.length - 1]) ? parts.slice(0, -1) : parts;
  const src = dirs.indexOf('src');
  return (src >= 0 ? dirs.slice(0, src + 1 + SRC_DEPTH) : dirs).join('/') || 'unplaced';
}

/** One `<kind>: <rule>` per distinct guard; entries answering `none` give their why. */
function guardsOf(entries: readonly LedgerEntry[]): string[] {
  const named = entries.flatMap((e) =>
    e.guard && e.guard.kind !== 'none' ? [`${e.guard.kind}: ${e.guard.rule}`] : [],
  );
  if (named.length > 0) return [...new Set(named)];
  const why = entries.flatMap((e) => (e.guard?.kind === 'none' ? [e.guard.why] : []));
  return why.length > 0 ? [`none (${[...new Set(why)].join('; ')})`] : [];
}

interface Group {
  owner: string;
  entries: LedgerEntry[];
}

const sum = (xs: readonly LedgerEntry[], f: (e: LedgerEntry) => number) =>
  xs.reduce((a, e) => a + f(e), 0);

const touched = (xs: readonly LedgerEntry[]) => new Set(xs.flatMap((e) => e.touches?.files ?? []));

/** Greedy chunks under the LOC and file caps; one over-cap entry stands alone. */
function split(entries: readonly LedgerEntry[]): LedgerEntry[][] {
  const out: LedgerEntry[][] = [];
  let cur: LedgerEntry[] = [];
  for (const e of entries) {
    const next = [...cur, e];
    if (
      cur.length > 0 &&
      (sum(next, (x) => x.netLoc) > MAX_PHASE_LOC || touched(next).size > MAX_PHASE_FILES)
    ) {
      out.push(cur);
      cur = [e];
    } else cur = next;
  }
  if (cur.length > 0) out.push(cur);
  return out;
}

/** Groups by owner, merges one subsystem's groups up to the minimum size, then splits. */
export function proposePhases(ledger: readonly LedgerEntry[]): Phase[] {
  const ranked = ledger.filter((e) => e.priority > 0);
  const byOwner = new Map<string, LedgerEntry[]>();
  for (const e of ranked) byOwner.set(ownerOf(e), [...(byOwner.get(ownerOf(e)) ?? []), e]);
  const bySubsystem = new Map<string, Group[]>();
  for (const [owner, entries] of byOwner) {
    const key = areaOfDir(owner.split('/'));
    bySubsystem.set(key, [...(bySubsystem.get(key) ?? []), { owner, entries }]);
  }
  const merged: { subsystem: string; owners: string[]; entries: LedgerEntry[] }[] = [];
  for (const [subsystem, groups] of [...bySubsystem].sort(([a], [b]) => (a < b ? -1 : 1))) {
    groups.sort((a, b) => sum(b.entries, (e) => e.netLoc) - sum(a.entries, (e) => e.netLoc));
    let cur = { subsystem, owners: [] as string[], entries: [] as LedgerEntry[] };
    const flush = () => {
      if (cur.entries.length === 0) return;
      const small = sum(cur.entries, (e) => e.netLoc) < MIN_PHASE_LOC;
      const prev = merged.filter((m) => m.subsystem === subsystem).at(-1);
      if (small && prev) {
        prev.owners.push(...cur.owners);
        prev.entries.push(...cur.entries);
      } else merged.push(cur);
      cur = { subsystem, owners: [], entries: [] };
    };
    for (const g of groups) {
      cur.owners.push(g.owner);
      cur.entries.push(...g.entries);
      if (sum(cur.entries, (e) => e.netLoc) >= MIN_PHASE_LOC) flush();
    }
    flush();
  }
  const phases: Omit<Phase, 'order'>[] = [];
  for (const m of merged) {
    const parts = split(m.entries.sort((a, b) => b.priority - a.priority));
    for (const [i, part] of parts.entries()) {
      const risk = part
        .map((e): Risk => e.risk ?? 'low')
        .reduce((a, r) => (RISK_RANK[r] > RISK_RANK[a] ? r : a), 'low' as Risk);
      phases.push({
        title: `Dedupe ${m.subsystem}${parts.length > 1 ? ` part ${i + 1}` : ''}: ${[...new Set(m.owners)].slice(0, 3).join(', ')}`,
        candidates: part.map((e) => e.candidate),
        netLoc: sum(part, (e) => e.netLoc),
        priority: Math.round(sum(part, (e) => e.priority) * 100) / 100,
        risk,
        files: [...touched(part)].sort(),
        tests: [...new Set(part.map((e) => e.design?.tests ?? '').filter(Boolean))],
        guards: guardsOf(part),
      });
    }
  }
  phases.sort(
    (a, b) =>
      b.priority - a.priority ||
      RISK_RANK[a.risk] - RISK_RANK[b.risk] ||
      (a.title < b.title ? -1 : 1),
  );
  return phases.map((p, i) => ({ ...p, order: i + 1 }));
}

export function renderPhases(phases: readonly Phase[]): string {
  const out = [HEADING, ''];
  for (const p of phases) {
    out.push(
      `### ${p.order}. ${p.title}`,
      '',
      `- Candidates: ${p.candidates.join(', ')}`,
      `- Net LOC: ${p.netLoc}, risk ${p.risk}, priority ${p.priority}`,
      `- Files (${p.files.length}): ${p.files.slice(0, 40).join(', ')}${p.files.length > 40 ? ', ...' : ''}`,
      `- Tests: ${p.tests.length > 0 ? p.tests.join('; ') : 'none named'}`,
      ...(p.guards.length > 0 ? p.guards : ['none (adjudication named no guard)']).map(
        (g) => `- Guard: ${g}`,
      ),
      '',
    );
  }
  out.push(
    `### ${phases.length + 1}. Remove audit data`,
    '',
    `- Delete \`${CLEANUP_DIRS}\` once every earlier follow-up landed.`,
    '- Keep the toolkit, config, ledger, baseline, `testdata/confirmed.json`, `testdata/index/`, `testdata/spend/`, `testdata/p808/` and `testdata/p811/`.',
    '',
  );
  return out.join('\n');
}

/** Plan with its follow-up section replaced (later `## ` sections kept), or appended if absent. */
export function withSection(plan: string, section: string): string {
  const at = SECTION.exec(plan)?.index ?? -1;
  if (at < 0) return `${plan.trimEnd()}\n\n${section}`;
  const rest = plan.slice(at + 1);
  const next = NEXT_HEADING.exec(rest);
  const tail = next ? `\n${rest.slice(next.index + 1)}` : '';
  return `${plan.slice(0, at)}${section.trimEnd()}\n${tail}`;
}

function main(): number {
  const ledgerPath = dataPath(ROOT, 'ledger.json');
  if (!existsSync(ledgerPath)) {
    console.error('followups: no ledger.json, run dup:ledger first');
    return 1;
  }
  const phases = proposePhases(readJson<{ entries: LedgerEntry[] }>(ledgerPath).entries);
  writeJson(dataPath(ROOT, 'followups.json'), phases);
  const planPath = join(PLANS_DIR, 'P807.md');
  writeFileSync(planPath, withSection(readFileSync(planPath, 'utf8'), renderPhases(phases)));
  console.log(`followups: ${phases.length} phases plus cleanup, appended to ${planPath}`);
  return 0;
}

if (import.meta.main) process.exit(main());
