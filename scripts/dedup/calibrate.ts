#!/usr/bin/env bun
/**
 * Calibration metrics, Sonnet against Opus (the reference) per slice class.
 *   bun scripts/dedup/calibrate.ts --round <n> [--tree <dir>]
 *   bun scripts/dedup/calibrate.ts --round <n> --decide     (writes calibration/decision.json)
 * K: Cohen's kappa on `generic`. R: generic recall. L: verb.object agreement among symbols both
 * mark generic. V: share of the class's Sonnet files the validator passes.
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, readJson, seededRandom, shuffled, writeJson } from './config';
import { sliceClass } from './manifest';
import type { Decision, InventoryRecord, Model } from './schema';
import { calibrationPath } from './status';
import { loadTree, type Tree, validateUnit } from './validate';

const CLASSES = ['go', 'frontend', 'test'] as const;
type SliceClass = (typeof CLASSES)[number];

const PASS = { K: 0.7, R: 0.85, L: 0.75, V: 1 };
const SAMPLE_MAX = 80;

type Rec = Pick<InventoryRecord, 'id' | 'file' | 'line' | 'generic' | 'label' | 'behavior'>;

function readRecords(path: string): Map<string, Rec> {
  const out = new Map<string, Rec>();
  if (!existsSync(path)) return out;
  for (const text of readFileSync(path, 'utf8').split('\n')) {
    if (text.trim() === '') continue;
    const r = JSON.parse(text) as Rec & { kind: string };
    if (r.kind !== 'slice-done' && r.kind !== 'file-none') out.set(r.id, r);
  }
  return out;
}

function kappa(pairs: readonly [boolean, boolean][]): number {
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
  const both = pairs.filter(([a, b]) => a.generic && b.generic);
  const m = {
    slices: slices.map((s) => s.id),
    pairs: pairs.length,
    K: round3(kappa(pairs.map(([a, b]) => [a.generic, b.generic]))),
    R: round3(ratio(both.length, opusGeneric.size)),
    L: round3(
      ratio(
        both.filter(([a, b]) => verbObject(a.label) === verbObject(b.label)).length,
        both.length,
      ),
    ),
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
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  const round = Number(o.round);
  const reportPath = dataPath(tree, 'calibration', `round-${round}.json`);
  if (o.decide) return decide(tree, reportPath);
  const t = loadTree(tree);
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
