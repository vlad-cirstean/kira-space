#!/usr/bin/env bun
/**
 * Go/no-go gate: duplicate yield on the calibration sample, extrapolated to the repo.
 *   bun scripts/dedup/gate.ts --scope                    (gate worktree: keep in-sample candidates)
 *   bun scripts/dedup/gate.ts --report <chapter tree>    (gate worktree: write gate.json and md)
 * `--scope` copies the unfiltered candidates to testdata/gate/all-candidates.json, rewrites
 * testdata/candidates.json and writes testdata/gate/scope.json. `--report` reads ledger, signals
 * and manifest from this tree and writes testdata/gate.json plus the gate report into the chapter
 * tree.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, type Pass, PLANS_DIR, ROOT, readJson, writeJson } from './config';
import type { FileEntry } from './files';
import type { LedgerEntry } from './ledger';
import type { Manifest } from './manifest';
import { unionLines } from './ratchet';
import type { Candidate, DecisionKind, SignalRecord } from './schema';

export const GO_SHARE = 0.02;
export const NO_GO_SHARE = 0.005;
export const GO_CLUSTERS = 5;
export const NO_GO_CLUSTERS = 2;
export const FLAG_SHARE = 0.5;

export type Decision = 'go' | 'limited' | 'no-go';
export type PassNumbers = Record<Pass, number>;

const CONFIRMED: readonly DecisionKind[] = ['merge', 'merge-partial', 'delete', 'use-library'];

/** Gate rule for a confirmed cluster: actionable decision, positive net LOC, not refuted. */
export function isGateCluster(e: LedgerEntry): boolean {
  return (
    e.type !== 'dead' &&
    !e.exempt &&
    e.refute !== null &&
    e.refute.outcome !== 'refuted' &&
    e.decision !== null &&
    CONFIRMED.includes(e.decision) &&
    e.netLoc > 0
  );
}
const SIGNAL_SOURCE = /^(?:jscpd|dupl|codegraph|jaccard)/;
const PASSES: readonly Pass[] = ['prod', 'test'];

export function isSignalSourced(c: Pick<Candidate, 'sources'>): boolean {
  return c.sources.some((s) => SIGNAL_SOURCE.test(s));
}

/** Calibration share of each pass: sample lines over repo lines at base. */
export function sharesOf(manifest: Manifest): PassNumbers {
  const sum = (pass: Pass, sample: boolean) =>
    manifest.slices
      .filter((s) => s.pass === pass && (!sample || s.calibration))
      .reduce((n, s) => n + s.lines, 0);
  return {
    prod: sum('prod', true) / sum('prod', false),
    test: sum('test', true) / sum('test', false),
  };
}

export interface Extrapolation {
  E_loc: number;
  E_sig: number;
  /** Decision figure: the lower of the two. */
  E: number;
}

/**
 * `N` confirmed net LOC per pass in the sample, `shares` the sample's LOC share, `d` the clone
 * density (lines in signal clones) in the sample and repo-wide. A pass without sample clones has
 * no density ratio: its E_sig term falls back to the LOC share.
 */
export function extrapolate(
  N: PassNumbers,
  shares: PassNumbers,
  d: { cal: PassNumbers; repo: PassNumbers },
): Extrapolation {
  let E_loc = 0;
  let E_sig = 0;
  for (const p of PASSES) {
    E_loc += N[p] / shares[p];
    E_sig += N[p] * (d.cal[p] > 0 ? d.repo[p] / d.cal[p] : 1 / shares[p]);
  }
  return { E_loc, E_sig, E: Math.min(E_loc, E_sig) };
}

/** Which of the three outcomes: no-go checks first; the GO test also needs `families >= 2`. */
export function decide(E: number, C: number, families: number, prodLoc: number): Decision {
  if (E < NO_GO_SHARE * prodLoc || C < NO_GO_CLUSTERS) return 'no-go';
  if (E >= GO_SHARE * prodLoc && C >= GO_CLUSTERS && families >= 2) return 'go';
  return 'limited';
}

export interface Confirmed {
  id: string;
  type: Candidate['type'];
  netLoc: number;
  outcome: 'upheld' | 'weakened';
  /** Net LOC per pass, split by member lines. */
  byPass: PassNumbers;
}

export function sumPasses(items: readonly Pick<Confirmed, 'byPass'>[]): PassNumbers {
  return {
    prod: items.reduce((n, c) => n + c.byPass.prod, 0),
    test: items.reduce((n, c) => n + c.byPass.test, 0),
  };
}

/** The candidate whose net LOC exceeds half of the total, if any. */
export function flaggedCluster(items: readonly Confirmed[]): Confirmed | null {
  const total = items.reduce((n, c) => n + c.netLoc, 0);
  return items.find((c) => c.netLoc > FLAG_SHARE * total) ?? null;
}

/** netLoc split between passes in proportion to the member lines each pass holds. */
export function splitByPass(
  netLoc: number,
  members: readonly { lines: number; pass: Pass }[],
): PassNumbers {
  const total = members.reduce((n, m) => n + m.lines, 0);
  const out: PassNumbers = { prod: 0, test: 0 };
  if (total === 0) return out;
  for (const m of members) out[m.pass] += (netLoc * m.lines) / total;
  return out;
}

/** Capability ids are `K-<family>-NN`. */
export function objectFamily(capability: string | null): string | null {
  return capability ? (/^K-(.+)-\d+$/.exec(capability)?.[1] ?? null) : null;
}

/** Hit set H: object families of confirmed capability candidates and family candidates' ids. */
export function hitSet(confirmed: readonly Candidate[]): string[] {
  const out = new Set<string>();
  for (const c of confirmed) {
    const f = c.type === 'family' ? c.family : objectFamily(c.capability);
    if (f) out.add(f);
  }
  return [...out].sort();
}

export interface GateScope {
  slices: string[];
  families: string[];
}

/** Slices holding a member of a repo-wide family candidate in H or a signal-sourced candidate. */
export function limitedScope(
  all: readonly Candidate[],
  H: readonly string[],
  sliceOf: ReadonlyMap<string, string>,
): GateScope {
  const slices = new Set<string>();
  for (const c of all) {
    if (c.exempt) continue;
    const hit =
      (c.type === 'family' && c.family !== undefined && H.includes(c.family)) || isSignalSourced(c);
    if (!hit) continue;
    for (const m of c.members) {
      const s = sliceOf.get(m.file);
      if (s) slices.add(s);
    }
  }
  return { slices: [...slices].sort(), families: [...H] };
}

/** The committed gate record of a tree, or null before the gate ran. */
export function loadGate(tree: string): Pick<GateRecord, 'decision' | 'scope'> | null {
  const path = dataPath(tree, 'gate.json');
  return existsSync(path) ? readJson<GateRecord>(path) : null;
}

function loadTree(tree: string) {
  const manifest = readJson<Manifest>(dataPath(tree, 'manifest.json'));
  const files = readJson<{ files: FileEntry[] }>(dataPath(tree, 'files.json')).files;
  return { manifest, classOf: new Map(files.map((f) => [f.path, f.class])) };
}

function scopeMode(): number {
  const { manifest } = loadTree(ROOT);
  const sample = new Set(manifest.slices.filter((s) => s.calibration).flatMap((s) => s.files));
  const all = loadCandidates();
  const kept = all.filter((c) => c.members.every((m) => sample.has(m.file)));
  writeJson(dataPath(ROOT, 'gate', 'all-candidates.json'), { candidates: all });
  writeJson(dataPath(ROOT, 'candidates.json'), { candidates: kept });
  writeJson(dataPath(ROOT, 'gate', 'scope.json'), {
    kept: kept.length,
    dropped: all.length - kept.length,
  });
  console.log(`gate: kept ${kept.length} of ${all.length} candidates`);
  return 0;
}

function signalInstances(): { file: string; start: number; end: number }[] {
  const out: { file: string; start: number; end: number }[] = [];
  for (const source of ['jscpd', 'dupl']) {
    const path = dataPath(ROOT, 'signals', `${source}.jsonl`);
    if (!existsSync(path)) throw new Error(`${path}: missing, run dup:signals`);
    for (const line of readFileSync(path, 'utf8').split('\n')) {
      if (!line.trim()) continue;
      for (const m of (JSON.parse(line) as SignalRecord).members) {
        out.push({ file: m.file, start: m.start, end: m.end });
      }
    }
  }
  return out;
}

const fmt = (n: number) => Math.round(n).toLocaleString('en-US');
const pct = (n: number) => `${(n * 100).toFixed(2)}%`;

export interface GateRecord {
  base: string;
  shares: PassNumbers;
  d: { cal: PassNumbers; repo: PassNumbers };
  N: PassNumbers;
  C: number;
  families: string[];
  E_loc: number;
  E_sig: number;
  E_det: number;
  E: { low: number; high: number; decision: number };
  flagged: { id: string; netLoc: number } | null;
  thresholds: {
    prodLoc: number;
    go: number;
    noGo: number;
    goClusters: number;
    noGoClusters: number;
  };
  decision: Decision;
  scope: GateScope | null;
}

function render(g: GateRecord, confirmed: readonly Confirmed[], dead: number): string {
  const rows = [...confirmed]
    .sort((a, b) => b.netLoc - a.netLoc || (a.id < b.id ? -1 : 1))
    .map((c) => `| ${c.id} | ${c.type} | ${fmt(c.netLoc)} | ${c.outcome} |`);
  return `${[
    '# P807 gate',
    '',
    `Decision: **${g.decision}**. Base \`${g.base}\`.`,
    '',
    `Confirmed clusters C = ${g.C} across ${g.families.length} families (${g.families.join(', ') || '-'}). ` +
      `Dead candidates reported, not counted: ${dead}.`,
    '',
    `Confirmed net LOC in the sample: prod ${fmt(g.N.prod)}, test ${fmt(g.N.test)}.`,
    `Sample shares: prod ${pct(g.shares.prod)}, test ${pct(g.shares.test)}.`,
    `Clone-density lines (jscpd plus dupl, interval union): prod ${fmt(g.d.cal.prod)} in sample of ${fmt(g.d.repo.prod)}, test ${fmt(g.d.cal.test)} of ${fmt(g.d.repo.test)}.`,
    '',
    '## Formulas',
    '',
    '- E_loc = N_prod / s_prod + N_test / s_test',
    '- E_sig = sum over passes of N_p x d_p(repo) / d_p(sample); a pass without sample clones falls back to 1 / s_p',
    '- E = min(E_loc, E_sig); E_det = r x sum of estLines of repo-wide signal candidates (reported, not gated)',
    `- GO: E >= ${pct(GO_SHARE)} of prod LOC and C >= ${GO_CLUSTERS} across >= 2 families. NO-GO: E < ${pct(NO_GO_SHARE)} or C < ${NO_GO_CLUSTERS}. Else limited GO.`,
    '',
    '## Figures',
    '',
    `- E_loc ${fmt(g.E_loc)}, E_sig ${fmt(g.E_sig)}, E_det ${fmt(g.E_det)} lines.`,
    `- E (decision) ${fmt(g.E.decision)}; low (upheld only) ${fmt(g.E.low)}, high (upheld plus weakened with overrides) ${fmt(g.E.high)}.`,
    `- Thresholds on prod LOC ${fmt(g.thresholds.prodLoc)}: GO ${fmt(g.thresholds.go)}, NO-GO ${fmt(g.thresholds.noGo)}.`,
    g.flagged
      ? `- Flagged: ${g.flagged.id} holds ${fmt(g.flagged.netLoc)} net lines, over ${FLAG_SHARE * 100}% of the total. The decision figure excludes it.`
      : '- No single cluster holds over 50% of the total.',
    '',
    '## Bias',
    '',
    'Calibration slices are chosen, not random: dense, interface-parallel code (dbmcp, connections, studio API, dbmcpflow). E_loc overstates; E_sig corrects with clone density, so the lower figure decides.',
    '',
    g.scope
      ? `## Limited GO scope\n\nFamilies: ${g.scope.families.join(', ') || '-'}. ${g.scope.slices.length} slices: ${g.scope.slices.join(', ')}.`
      : '',
    '',
    '## Confirmed clusters',
    '',
    '| id | type | netLoc | refute |',
    '|----|------|--------|--------|',
    ...rows,
  ].join('\n')}\n`;
}

function reportMode(chapterTree: string): number {
  const { manifest, classOf } = loadTree(ROOT);
  const candidates = loadCandidates();
  const byId = new Map(candidates.map((c) => [c.id, c]));
  const all = readJson<{ candidates: Candidate[] }>(
    dataPath(ROOT, 'gate', 'all-candidates.json'),
  ).candidates;
  const ledger = readJson<{ entries: LedgerEntry[] }>(dataPath(ROOT, 'ledger.json')).entries;

  const open = ledger.filter(
    (e) => !e.exempt && e.type !== 'dead' && (e.decision === null || e.refute === null),
  );
  if (open.length > 0) {
    console.error(`gate: ${open.length} candidates lack a verdict, first ${open[0].candidate}`);
    return 1;
  }

  const confirmed: Confirmed[] = [];
  for (const e of ledger) {
    const c = byId.get(e.candidate);
    if (!c || !isGateCluster(e) || !e.refute) continue;
    const members = c.members.map(
      (m) => ({ lines: m.lines, pass: classOf.get(m.file) === 'test' ? 'test' : 'prod' }) as const,
    );
    confirmed.push({
      id: e.candidate,
      type: e.type,
      netLoc: e.netLoc,
      outcome: e.refute.outcome as 'upheld' | 'weakened',
      byPass: splitByPass(e.netLoc, members),
    });
  }

  const shares = sharesOf(manifest);
  const sample = new Set(manifest.slices.filter((s) => s.calibration).flatMap((s) => s.files));
  const instances = signalInstances();
  const density = (keep: (file: string) => boolean): PassNumbers => ({
    prod: unionLines(instances.filter((i) => classOf.get(i.file) === 'prod' && keep(i.file))),
    test: unionLines(instances.filter((i) => classOf.get(i.file) === 'test' && keep(i.file))),
  });
  const d = { cal: density((f) => sample.has(f)), repo: density(() => true) };

  const flagged = flaggedCluster(confirmed);
  const basis = flagged ? confirmed.filter((c) => c !== flagged) : confirmed;
  const N = sumPasses(basis);
  const ex = extrapolate(N, shares, d);
  const upheld = confirmed.filter((c) => c.outcome === 'upheld' && c !== flagged);
  const low = extrapolate(sumPasses(upheld), shares, d).E;
  const high = extrapolate(N, shares, d).E;

  const prodLoc = manifest.slices.filter((s) => s.pass === 'prod').reduce((n, s) => n + s.lines, 0);
  const confirmedCandidates = confirmed.map((c) => byId.get(c.id) as Candidate);
  const H = hitSet(confirmedCandidates);
  const decision = decide(ex.E, confirmed.length, H.length, prodLoc);

  const signalIn = candidates.filter((c) => !c.exempt && isSignalSourced(c));
  const confirmedSignal = confirmed.filter((c) => isSignalSourced(byId.get(c.id) as Candidate));
  const denom = signalIn.reduce((n, c) => n + c.estLines, 0);
  const r = denom > 0 ? confirmedSignal.reduce((n, c) => n + c.netLoc, 0) / denom : 0;
  const E_det =
    r * all.filter((c) => !c.exempt && isSignalSourced(c)).reduce((n, c) => n + c.estLines, 0);

  const sliceOf = new Map(manifest.slices.flatMap((s) => s.files.map((f) => [f, s.id] as const)));
  const record: GateRecord = {
    base: manifest.base,
    shares,
    d,
    N,
    C: confirmed.length,
    families: H,
    E_loc: ex.E_loc,
    E_sig: ex.E_sig,
    E_det,
    E: { low, high, decision: ex.E },
    flagged: flagged ? { id: flagged.id, netLoc: flagged.netLoc } : null,
    thresholds: {
      prodLoc,
      go: GO_SHARE * prodLoc,
      noGo: NO_GO_SHARE * prodLoc,
      goClusters: GO_CLUSTERS,
      noGoClusters: NO_GO_CLUSTERS,
    },
    decision,
    scope: decision === 'limited' ? limitedScope(all, H, sliceOf) : null,
  };

  const tree = resolve(chapterTree);
  writeJson(dataPath(tree, 'gate.json'), record);
  const plans = tree === ROOT ? PLANS_DIR : join(tree, 'docs', 'v0.3.30', 'plans');
  mkdirSync(plans, { recursive: true });
  const dead = ledger.filter((e) => e.type === 'dead' && !e.exempt).length;
  writeFileSync(join(plans, 'P807-gate.md'), render(record, confirmed, dead));
  console.log(`gate: ${decision} (E ${fmt(ex.E)}, C ${confirmed.length}, ${H.length} families)`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: { scope: { type: 'boolean', default: false }, report: { type: 'string' } },
  });
  if (o.scope) return scopeMode();
  if (o.report) return reportMode(o.report);
  console.error('gate: pass --scope or --report <chapter tree>');
  return 2;
}

if (import.meta.main) process.exit(main());
