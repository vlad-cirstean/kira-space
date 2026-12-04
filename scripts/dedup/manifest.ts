#!/usr/bin/env bun
/**
 * Deterministic slicing of the classified files into map units.
 * Usage: bun scripts/dedup/manifest.ts [--check]
 * Reads testdata/files.json, writes testdata/manifest.json (`--check` only verifies coverage).
 */
import { existsSync, readdirSync } from 'node:fs';
import { parseArgs } from 'node:util';
import {
  areaOf,
  areaOfDir,
  byCodepoint,
  CALIBRATION_PREFIXES,
  dataPath,
  langOf,
  PASS_PARAMS,
  type Pass,
  ROOT,
  readJson,
  STREAMS,
  type Stream,
  treeFiles,
  writeJson,
} from './config';
import type { FileEntry, FileRule } from './files';

export interface Slice {
  id: string;
  pass: Pass;
  stream: Stream;
  lines: number;
  calibration: boolean;
  files: string[];
}

export interface Manifest {
  v: 1;
  base: string;
  params: Record<Pass, [number, number]>;
  slices: Slice[];
  excluded: { path: string; rule: FileRule }[];
}

interface Unit {
  key: string;
  area: string;
  files: FileEntry[];
  lines: number;
}

/** Atomic units: the shortest ancestor directory that fits `max`, else the file alone. */
function atomicUnits(files: readonly FileEntry[], max: number): Unit[] {
  const dirTotals = new Map<string, number>();
  for (const f of files) {
    const parts = f.path.split('/').slice(0, -1);
    for (let i = 0; i <= parts.length; i++) {
      const dir = parts.slice(0, i).join('/');
      dirTotals.set(dir, (dirTotals.get(dir) ?? 0) + f.lines);
    }
  }
  const units = new Map<string, Unit>();
  const order: Unit[] = [];
  for (const f of files) {
    const parts = f.path.split('/').slice(0, -1);
    let key = f.path;
    let area = areaOf(f.path);
    for (let i = 0; i <= parts.length; i++) {
      const dir = parts.slice(0, i).join('/');
      if ((dirTotals.get(dir) ?? 0) <= max) {
        key = `${dir}/`;
        area = areaOfDir(parts.slice(0, i));
        break;
      }
    }
    let u = units.get(key);
    if (!u) {
      u = { key, area, files: [], lines: 0 };
      units.set(key, u);
      order.push(u);
    }
    u.files.push(f);
    u.lines += f.lines;
  }
  return order;
}

function cutSlices(units: readonly Unit[], pass: Pass): Omit<Slice, 'stream' | 'calibration'>[] {
  const { max, min, prefix } = PASS_PARAMS[pass];
  const slices: Omit<Slice, 'stream' | 'calibration'>[] = [];
  let cur: Unit[] = [];
  let curLines = 0;
  const close = () => {
    if (cur.length === 0) return;
    slices.push({
      id: `${prefix}${String(slices.length + 1).padStart(3, '0')}`,
      pass,
      lines: curLines,
      files: cur.flatMap((u) => u.files.map((f) => f.path)),
    });
    cur = [];
    curLines = 0;
  };
  for (const u of units) {
    const areaChanged = cur.length > 0 && cur[cur.length - 1].area !== u.area;
    if (cur.length > 0 && (curLines + u.lines > max || (areaChanged && curLines >= min))) close();
    cur.push(u);
    curLines += u.lines;
  }
  close();
  // A short tail (root config files sort last) would cost a whole agent run: fold it back.
  const last = slices[slices.length - 1];
  const prev = slices[slices.length - 2];
  if (prev && last.lines < min && prev.lines + last.lines <= max) {
    prev.lines += last.lines;
    prev.files.push(...last.files);
    slices.pop();
  }
  return slices;
}

/** Contiguous runs of near-equal line totals: a slice goes to the stream of its midpoint. */
function assignStreams(slices: Omit<Slice, 'stream' | 'calibration'>[]): Stream[] {
  const total = slices.reduce((s, x) => s + x.lines, 0);
  let cum = 0;
  return slices.map((s) => {
    const mid = cum + s.lines / 2;
    cum += s.lines;
    return STREAMS[Math.min(STREAMS.length - 1, Math.floor((mid / total) * STREAMS.length))];
  });
}

export function buildSlices(entries: readonly FileEntry[], pass: Pass): Slice[] {
  const files = entries.filter((e) => e.class === pass).sort((a, b) => byCodepoint(a.path, b.path));
  const slices = cutSlices(atomicUnits(files, PASS_PARAMS[pass].max), pass);
  const streams = assignStreams(slices);
  return slices.map((s, i) => ({
    ...s,
    stream: streams[i],
    calibration: s.files.some((f) => CALIBRATION_PREFIXES[pass].some((p) => f.startsWith(p))),
  }));
}

export function buildManifest(base: string, entries: readonly FileEntry[]): Manifest {
  return {
    v: 1,
    base,
    params: {
      prod: [PASS_PARAMS.prod.max, PASS_PARAMS.prod.min],
      test: [PASS_PARAMS.test.max, PASS_PARAMS.test.min],
    },
    slices: [...buildSlices(entries, 'prod'), ...buildSlices(entries, 'test')],
    excluded: entries
      .filter((e) => e.class !== 'prod' && e.class !== 'test')
      .map((e) => ({ path: e.path, rule: e.rule })),
  };
}

/** Problems when the tracked files are not exactly slice files plus named exclusions, once each. */
export function coverageProblems(m: Manifest, tracked: readonly string[]): string[] {
  const problems: string[] = [];
  const seen = new Map<string, string>();
  const note = (path: string, where: string) => {
    const prev = seen.get(path);
    if (prev) problems.push(`${path}: in ${prev} and ${where}`);
    else seen.set(path, where);
  };
  for (const s of m.slices) for (const f of s.files) note(f, `slice ${s.id}`);
  for (const e of m.excluded) note(e.path, `exclusion ${e.rule}`);
  const trackedSet = new Set(tracked);
  for (const t of tracked)
    if (!seen.has(t)) problems.push(`${t}: tracked, in no slice or exclusion`);
  for (const p of seen.keys()) if (!trackedSet.has(p)) problems.push(`${p}: listed, not tracked`);
  for (const s of m.slices) {
    if (s.files.length === 0) problems.push(`slice ${s.id}: empty`);
    if (s.lines > PASS_PARAMS[s.pass].max)
      problems.push(`slice ${s.id}: ${s.lines} lines over max`);
  }
  return problems;
}

/** Class of a slice for model choice: test, go, or frontend (non-Go prod, by dominant lines). */
export function sliceClass(
  s: Slice,
  entries: ReadonlyMap<string, FileEntry>,
): 'go' | 'frontend' | 'test' {
  if (s.pass === 'test') return 'test';
  let go = 0;
  let other = 0;
  for (const f of s.files) {
    const lines = entries.get(f)?.lines ?? 0;
    if (langOf(f) === 'go') go += lines;
    else other += lines;
  }
  return go >= other ? 'go' : 'frontend';
}

export function inventoryExists(): boolean {
  const dir = dataPath(ROOT, 'inventory');
  return existsSync(dir) && readdirSync(dir).some((n) => n.endsWith('.jsonl'));
}

function summary(m: Manifest): string[] {
  const out: string[] = [];
  for (const pass of ['prod', 'test'] as const) {
    const s = m.slices.filter((x) => x.pass === pass);
    const lines = s.map((x) => x.lines);
    const mean = Math.round(lines.reduce((a, b) => a + b, 0) / Math.max(1, s.length));
    out.push(
      `${pass}: ${s.length} slices, lines min ${Math.min(...lines)} max ${Math.max(...lines)} mean ${mean}, ` +
        `${s.filter((x) => x.calibration).length} calibration`,
    );
    for (const letter of STREAMS) {
      const st = s.filter((x) => x.stream === letter);
      out.push(
        `  stream ${letter}: ${st.length} slices, ${st.reduce((a, b) => a + b.lines, 0)} lines`,
      );
    }
  }
  const byRule = new Map<string, number>();
  for (const e of m.excluded) byRule.set(e.rule, (byRule.get(e.rule) ?? 0) + 1);
  out.push(
    `excluded: ${m.excluded.length} files (${[...byRule]
      .sort()
      .map(([r, n]) => `${r} ${n}`)
      .join(', ')})`,
  );
  return out;
}

function main(): number {
  const { values: o } = parseArgs({ options: { check: { type: 'boolean', default: false } } });
  const filesPath = dataPath(ROOT, 'files.json');
  const { base, files } = readJson<{ base: string; files: FileEntry[] }>(filesPath);
  const manifestPath = dataPath(ROOT, 'manifest.json');
  if (o.check) {
    const m = readJson<Manifest>(manifestPath);
    const problems = coverageProblems(m, treeFiles(m.base));
    for (const p of problems) console.error(`manifest: ${p}`);
    if (problems.length > 0) return 1;
    for (const line of summary(m)) console.log(`manifest: ${line}`);
    console.log(`manifest: coverage clean at ${m.base}`);
    return 0;
  }
  if (existsSync(manifestPath) && inventoryExists()) {
    const prev = readJson<Manifest>(manifestPath);
    if (prev.base !== base) {
      console.error(`manifest: refuse to replace base ${prev.base} with ${base}: inventory exists`);
      return 1;
    }
  }
  const m = buildManifest(base, files);
  const problems = coverageProblems(m, treeFiles(base));
  for (const p of problems) console.error(`manifest: ${p}`);
  if (problems.length > 0) return 1;
  writeJson(manifestPath, m);
  for (const line of summary(m)) console.log(`manifest: ${line}`);
  console.log(`manifest: wrote ${manifestPath}`);
  return 0;
}

if (import.meta.main) process.exit(main());
