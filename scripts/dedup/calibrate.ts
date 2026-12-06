#!/usr/bin/env bun
/**
 * Calibration metrics, Sonnet against Opus (the reference) per slice class.
 *   bun scripts/dedup/calibrate.ts --round <n> [--tree <dir>]
 *   bun scripts/dedup/calibrate.ts --round <n> --decide     (writes calibration/decision.json)
 * K: Cohen's kappa on `generic`. R: generic recall. L: verb.object agreement among symbols both
 * mark generic. V: share of the class's Sonnet files the validator passes.
 *   bun scripts/dedup/calibrate.ts --run <dir>   b: records of <dir> against Opus round 2
 *   bun scripts/dedup/calibrate.ts --lean <dir> [--out <file>]   lean map records
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson, seededRandom, shuffled, writeJson } from './config';
import { sliceClass } from './manifest';
import { dropReason, fanInOf } from './mapper';
import { BASE_TREE } from './p808common';
import { canonLabels, recovered, sureClusters } from './recovery';
import type { Decision, InventoryRecord, Model } from './schema';
import { openIndex, type SkeletonUnit } from './skeleton';
import { calibrationPath } from './status';
import { readSpend } from './usage';
import { loadTree, type Tree, validateUnit } from './validate';

const CLASSES = ['go', 'frontend', 'test'] as const;
type SliceClass = (typeof CLASSES)[number];

const PASS = { K: 0.7, R: 0.85, L: 0.75, V: 1 };
const SAMPLE_MAX = 80;

type Rec = Pick<InventoryRecord, 'id' | 'file' | 'line' | 'generic' | 'label' | 'behavior'>;

export function readRecords(path: string): Map<string, Rec> {
  const out = new Map<string, Rec>();
  if (!existsSync(path)) return out;
  for (const text of readFileSync(path, 'utf8').split('\n')) {
    if (text.trim() === '') continue;
    const r = JSON.parse(text) as Rec & { kind: string };
    if (r.kind !== 'slice-done' && r.kind !== 'file-none') out.set(r.id, r);
  }
  return out;
}

export function kappa(pairs: readonly [boolean, boolean][]): number {
  const n = pairs.length;
  if (n === 0) return 0;
  const agree = pairs.filter(([a, b]) => a === b).length / n;
  const pa = pairs.filter(([a]) => a).length / n;
  const pb = pairs.filter(([, b]) => b).length / n;
  const chance = pa * pb + (1 - pa) * (1 - pb);
  return chance === 1 ? (agree === 1 ? 1 : 0) : (agree - chance) / (1 - chance);
}

const verbObject = (label: string) => label.split('.').slice(0, 2).join('.');
const ratio = (num: number, den: number) => (den === 0 ? 0 : num / den);
const round3 = (v: number) => Math.round(v * 1000) / 1000;

interface Disagreement {
  id: string;
  file: string;
  line: number;
  why: 'generic' | 'verb.object';
  sonnet: Pick<Rec, 'generic' | 'label' | 'behavior'>;
  opus: Pick<Rec, 'generic' | 'label' | 'behavior'>;
}

interface ClassResult {
  report: unknown;
  pass: boolean;
  disagreements: Disagreement[];
}

/** Pair count, kappa, recall and label agreement over Sonnet-Opus record pairs. */
function pairMetrics(pairs: [Rec, Rec][], opusGeneric: Set<string>) {
  const both = pairs.filter(([a, b]) => a.generic && b.generic);
  return {
    both,
    pairs: pairs.length,
    K: round3(kappa(pairs.map(([a, b]) => [a.generic, b.generic]))),
    R: round3(ratio(both.length, opusGeneric.size)),
    L: round3(
      ratio(
        both.filter(([a, b]) => verbObject(a.label) === verbObject(b.label)).length,
        both.length,
      ),
    ),
  };
}

function measureClass(t: Tree, cls: SliceClass, round: number): ClassResult | null {
  const slices = t.manifest.slices.filter((s) => s.calibration && sliceClass(s, t.entries) === cls);
  const pairs: [Rec, Rec][] = [];
  const opusGeneric = new Set<string>();
  let cleanFiles = 0;
  for (const s of slices) {
    const sonnetPath = resolve(t.tree, calibrationPath(s.id, 'sonnet', round));
    const sonnet = readRecords(sonnetPath);
    const opus = readRecords(resolve(t.tree, calibrationPath(s.id, 'opus', round)));
    for (const [id, ref] of opus) {
      if (ref.generic) opusGeneric.add(id);
      const mine = sonnet.get(id);
      if (mine) pairs.push([mine, ref]);
    }
    if (validateUnit(t, s.id, { path: sonnetPath, model: 'sonnet' as Model }).length === 0) {
      cleanFiles += 1;
    }
  }
  if (slices.length === 0 || pairs.length === 0) return null;
  const { both, ...base } = pairMetrics(pairs, opusGeneric);
  const m = {
    slices: slices.map((s) => s.id),
    ...base,
    labelEqual: round3(ratio(both.filter(([a, b]) => a.label === b.label).length, both.length)),
    V: round3(ratio(cleanFiles, slices.length)),
  };
  const passes = { K: m.K >= PASS.K, R: m.R >= PASS.R, L: m.L >= PASS.L, V: m.V >= PASS.V };
  const pass = Object.values(passes).every(Boolean);
  console.log(
    `calibrate: ${cls}: pairs ${m.pairs} K ${m.K} R ${m.R} L ${m.L} V ${m.V} ` +
      `(label-equal ${m.labelEqual}) ${pass ? 'PASS' : 'FAIL'}`,
  );
  const pick = (r: Rec) => ({ generic: r.generic, label: r.label, behavior: r.behavior });
  const disagreements: Disagreement[] = [];
  for (const [a, b] of pairs) {
    const why = disagreement(a, b);
    if (why)
      disagreements.push({
        id: b.id,
        file: b.file,
        line: b.line,
        why,
        sonnet: pick(a),
        opus: pick(b),
      });
  }
  return { report: { ...m, passes, pass }, pass, disagreements };
}

function disagreement(a: Rec, b: Rec): Disagreement['why'] | null {
  if (a.generic !== b.generic) return 'generic';
  return a.generic && verbObject(a.label) !== verbObject(b.label) ? 'verb.object' : null;
}

const OPUS_FRESH: Record<SliceClass, number> = { go: 178_000, frontend: 178_000, test: 322_000 };
const RUN_PASS = { R: 0.85, R_core: 0.9, L: 0.75, V: 1, overmark: 1.8, cost: 0.85, D: 0.85 };

interface RunClass {
  report: Record<string, unknown> | null;
  pass: boolean;
}

/** One class of a b run: metrics against Opus round 2 (and round 1 for R_core). */
function runClass(
  t: Tree,
  cls: SliceClass,
  dir: string,
  spend: readonly { unit: string; fresh: number }[],
  seen: { sonnet: Map<string, Rec>; opus: Map<string, Rec> },
): RunClass {
  const slices = t.manifest.slices.filter((s) => s.calibration && sliceClass(s, t.entries) === cls);
  const pairs: [Rec, Rec][] = [];
  const core = new Set<string>();
  const opusGeneric = new Set<string>();
  let sonnetGeneric = 0;
  let clean = 0;
  let fresh = 0;
  for (const s of slices) {
    const path = resolve(dir, `${s.id}.jsonl`);
    const sonnet = readRecords(path);
    const first = readRecords(resolve(t.tree, calibrationPath(s.id, 'opus', 1)));
    for (const [id, r] of sonnet) {
      seen.sonnet.set(id, r);
      sonnetGeneric += r.generic ? 1 : 0;
    }
    for (const [id, r] of readRecords(dataPath(t.tree, 'inventory', `${s.id}.jsonl`))) {
      seen.opus.set(id, r);
      if (r.generic) opusGeneric.add(id);
      if (r.generic && first.get(id)?.generic) core.add(id);
      const mine = sonnet.get(id);
      if (mine) pairs.push([mine, r]);
    }
    if (validateUnit(t, s.id, { path, model: 'sonnet' as Model }).length === 0) clean += 1;
    fresh += spend.filter((x) => x.unit === `b:${s.id}`).reduce((a, x) => a + x.fresh, 0);
  }
  if (slices.length === 0 || pairs.length === 0) return { report: null, pass: false };
  const { both: _both, ...base } = pairMetrics(pairs, opusGeneric);
  const sonnetAt = new Map(pairs.map(([a, b]) => [b.id, a]));
  const m = {
    slices: slices.map((s) => s.id),
    ...base,
    R_core: round3(ratio([...core].filter((id) => sonnetAt.get(id)?.generic).length, core.size)),
    V: round3(ratio(clean, slices.length)),
    overmark: round3(ratio(sonnetGeneric, opusGeneric.size)),
    cost: round3(ratio(fresh / slices.length, OPUS_FRESH[cls])),
  };
  const passes = {
    R: m.R >= RUN_PASS.R,
    R_core: m.R_core >= RUN_PASS.R_core,
    L: m.L >= RUN_PASS.L,
    V: m.V >= RUN_PASS.V,
    overmark: m.overmark <= RUN_PASS.overmark,
    cost: fresh > 0 && m.cost <= RUN_PASS.cost,
  };
  const pass = Object.values(passes).every(Boolean);
  console.log(`calibrate: ${cls}: ${JSON.stringify(m)}`);
  return {
    report: { ...m, sonnetFreshPerSlice: Math.round(fresh / slices.length), passes, pass },
    pass,
  };
}

/** b: one directory of Sonnet records per slice against Opus round 2 and round 1. */
function runMetrics(t: Tree, dir: string): number {
  const spend = readSpend().filter((s) => s.exp === 'b');
  const seen = { sonnet: new Map<string, Rec>(), opus: new Map<string, Rec>() };
  const res = CLASSES.map((cls) => [cls, runClass(t, cls, dir, spend, seen)] as const);
  const canon = canonLabels(t.tree);
  const clusters = sureClusters(t.tree).filter(
    (c) => new Set(c.members.filter((m) => seen.opus.has(m.id)).map((m) => m.file)).size >= 2,
  );
  const withOpus = clusters.filter((c) => recovered(c.members, seen.opus, t.vocab, canon));
  const withSonnet = clusters.filter((c) => recovered(c.members, seen.sonnet, t.vocab, canon));
  const missed = clusters.flatMap((c) =>
    c.members
      .filter((m) => seen.opus.get(m.id)?.generic && !seen.sonnet.get(m.id)?.generic)
      .map((m) => ({
        cluster: c.id,
        member: m.id,
        sonnet: seen.sonnet.get(m.id) ? 'non-generic' : 'no record',
      })),
  );
  const D = round3(ratio(withSonnet.length, withOpus.length));
  const pass = res.every(([, r]) => r.pass) && D >= RUN_PASS.D;
  writeJson(dataPath(t.tree, 'p808', 'b', 'results.json'), {
    thresholds: RUN_PASS,
    classes: Object.fromEntries(res.map(([c, r]) => [c, r.report])),
    D: {
      value: D,
      sonnet: withSonnet.length,
      opus: withOpus.length,
      testable: clusters.length,
      threshold: RUN_PASS.D,
    },
    missed,
    verdict: pass ? 'PASS' : 'FAIL',
  });
  console.log(
    `calibrate: D ${D} (${withSonnet.length}/${withOpus.length} of ${clusters.length} clusters), missed members ${missed.length}, ${pass ? 'PASS' : 'FAIL'}`,
  );
  return 0;
}

const LEAN_PASS = { K: 0.7, R: 0.85, L: 0.75, prefilterKeep: 0.85 };

/** Metrics of one record set against Opus round 2 over the same pairs. */
function againstRound2(mine: Map<string, Rec>, round2: Map<string, Rec>, core: Set<string>) {
  const pairs: [Rec, Rec][] = [];
  const opusGeneric = new Set<string>();
  for (const [id, ref] of round2) {
    if (ref.generic) opusGeneric.add(id);
    const m = mine.get(id);
    if (m) pairs.push([m, ref]);
  }
  const { both, ...base } = pairMetrics(pairs, opusGeneric);
  const at = new Map(pairs.map(([a, b]) => [b.id, a]));
  return {
    ...base,
    R_core: round3(ratio([...core].filter((id) => at.get(id)?.generic).length, core.size)),
    overmark: round3(ratio([...mine.values()].filter((r) => r.generic).length, opusGeneric.size)),
    labelEqual: round3(ratio(both.filter(([a, b]) => a.label === b.label).length, both.length)),
  };
}

interface LeanSet {
  lean: Map<string, Rec>;
  round1: Map<string, Rec>;
  round2: Map<string, Rec>;
  core: Set<string>;
  generic: number;
  kept: number;
}

/** Records of a class's slices: lean, Opus round 1 and 2, and how many Opus-generic units the
 * prefilter rule keeps. */
function collectLean(
  t: Tree,
  dir: string,
  slices: readonly { id: string }[],
  fan: ReturnType<typeof fanInOf>,
): LeanSet {
  const set: LeanSet = {
    lean: new Map(),
    round1: new Map(),
    round2: new Map(),
    core: new Set(),
    generic: 0,
    kept: 0,
  };
  for (const s of slices) {
    const first = readRecords(resolve(t.tree, calibrationPath(s.id, 'opus', 1)));
    const sk = new Map(
      readJson<SkeletonUnit[]>(dataPath(t.tree, 'skeleton', `${s.id}.json`)).map((u) => [u.id, u]),
    );
    for (const [id, r] of readRecords(resolve(dir, `${s.id}.jsonl`))) set.lean.set(id, r);
    for (const [id, r] of first) set.round1.set(id, r);
    for (const [id, r] of readRecords(dataPath(t.tree, 'inventory', `${s.id}.jsonl`))) {
      set.round2.set(id, r);
      if (r.generic && first.get(id)?.generic) set.core.add(id);
      const u = sk.get(id);
      if (!r.generic || !u) continue;
      set.generic += 1;
      const facts = { ...u, lines: u.end - u.line + 1, fanIn: fan(u.file, u.name, u.line) };
      if (dropReason(facts) === null) set.kept += 1;
    }
  }
  return set;
}

/** Lean records per class against Opus round 2, with Opus round 1 as the self-agreement ceiling
 * and the share of Opus-generic units the prefilter keeps. */
function leanMetrics(t: Tree, dir: string, out: string): number {
  const fan = fanInOf(
    openIndex(resolve(BASE_TREE, '.codegraph', 'codegraph.db'), { strict: true }),
  );
  const classes: Record<string, unknown> = {};
  let failed = false;
  for (const cls of CLASSES) {
    const slices = t.manifest.slices.filter(
      (s) => sliceClass(s, t.entries) === cls && existsSync(resolve(dir, `${s.id}.jsonl`)),
    );
    if (slices.length === 0) {
      console.log(`calibrate: ${cls}: no lean records`);
      continue;
    }
    const x = collectLean(t, dir, slices, fan);
    const m = { slices: slices.map((s) => s.id), ...againstRound2(x.lean, x.round2, x.core) };
    const ceiling = againstRound2(x.round1, x.round2, x.core);
    const prefilterKeep = round3(ratio(x.kept, x.generic));
    const passes = { K: m.K >= LEAN_PASS.K, R: m.R >= LEAN_PASS.R, L: m.L >= LEAN_PASS.L };
    const pass = Object.values(passes).every(Boolean);
    failed ||= !pass;
    console.log(
      `calibrate: ${cls}: pairs ${m.pairs} K ${m.K} R ${m.R} L ${m.L} R_core ${m.R_core} overmark ${m.overmark} label-equal ${m.labelEqual} ${pass ? 'PASS' : 'FAIL'}`,
    );
    console.log(
      `calibrate: ${cls}: ceiling (Opus round 1) K ${ceiling.K} R ${ceiling.R} L ${ceiling.L} R_core ${ceiling.R_core} overmark ${ceiling.overmark} label-equal ${ceiling.labelEqual}`,
    );
    console.log(
      `calibrate: ${cls}: prefilter keeps ${x.kept} of ${x.generic} Opus-generic units (${prefilterKeep}, need ${LEAN_PASS.prefilterKeep}) ${prefilterKeep >= LEAN_PASS.prefilterKeep ? 'PASS' : 'FAIL'}`,
    );
    classes[cls] = { ...m, ceiling, prefilterKeep, passes, pass };
  }
  writeJson(out, { thresholds: LEAN_PASS, classes });
  console.log(`calibrate: wrote ${out}`);
  return failed || Object.keys(classes).length === 0 ? 1 : 0;
}

function decide(tree: string, reportPath: string): number {
  const report = readJson<{ classes: Record<SliceClass, { pass: boolean } | null> }>(reportPath);
  const decision = Object.fromEntries(
    CLASSES.map((c) => [c, report.classes[c]?.pass ? 'sonnet' : 'opus']),
  ) as unknown as Decision;
  writeJson(dataPath(tree, 'calibration', 'decision.json'), decision);
  console.log(`calibrate: decision ${JSON.stringify(decision)}`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      round: { type: 'string', default: '1' },
      tree: { type: 'string' },
      decide: { type: 'boolean', default: false },
      run: { type: 'string' },
      lean: { type: 'string' },
      out: { type: 'string' },
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  const round = Number(o.round);
  const reportPath = dataPath(tree, 'calibration', `round-${round}.json`);
  if (o.decide) return decide(tree, reportPath);
  const t = loadTree(tree);
  if (o.run) return runMetrics(t, resolve(o.run));
  if (o.lean)
    return leanMetrics(
      t,
      resolve(o.lean),
      resolve(o.out ?? dataPath(tree, 'spend', 'lean-calibration.json')),
    );
  const classes: Record<string, unknown> = {};
  const sample: Disagreement[] = [];
  for (const cls of CLASSES) {
    const res = measureClass(t, cls, round);
    classes[cls] = res?.report ?? null;
    if (res) sample.push(...res.disagreements);
    else console.log(`calibrate: ${cls}: no calibration data`);
  }
  writeJson(reportPath, { round, base: t.manifest.base, thresholds: PASS, classes });
  const picked = shuffled(sample, seededRandom(`${t.manifest.base}:${round}`)).slice(0, SAMPLE_MAX);
  writeJson(dataPath(tree, 'calibration', `disagreements-${round}.json`), picked);
  console.log(`calibrate: wrote ${reportPath}; sample ${picked.length} of ${sample.length}`);
  return 0;
}

if (import.meta.main) process.exit(main());
