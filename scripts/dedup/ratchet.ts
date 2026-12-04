#!/usr/bin/env bun
/**
 * Duplication ratchet, lower-only. Usage: bun run lint:dup [--update]
 * Metrics, prod and test apart (generated and exemption paths excluded): `ts.*` jscpd lines in
 * clones, `go.*` dupl lines in clones, `family.<id>` implementation counts (prod only).
 * Fails when a metric is above scripts/dedup/baseline.json; `--update` writes only lowered values.
 */
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { parseArgs } from 'node:util';
import {
  DUPL_THRESHOLD,
  git,
  gitOk,
  JSCPD_MIN_LINES,
  JSCPD_MIN_TOKENS,
  ROOT,
  readJson,
  TOOL_DIR,
  writeJson,
} from './config';
import { extractUnits, matchFamilies } from './families';
import { classify } from './files';

export interface Instance {
  file: string;
  start: number;
  end: number;
}

export type Metrics = Record<string, number>;

interface Baseline {
  base: string;
  metrics: Metrics;
}

const BASELINE_PATH = join(TOOL_DIR, 'baseline.json');
const SHOWN = 40;

/** Distinct (file, line) pairs covered by any instance: interval union per file. */
export function unionLines(instances: readonly Instance[]): number {
  const byFile = new Map<string, [number, number][]>();
  for (const i of instances) {
    const list = byFile.get(i.file) ?? [];
    list.push([Math.min(i.start, i.end), Math.max(i.start, i.end)]);
    byFile.set(i.file, list);
  }
  let total = 0;
  for (const ranges of byFile.values()) {
    ranges.sort((a, b) => a[0] - b[0]);
    let [curStart, curEnd] = ranges[0];
    for (const [s, e] of ranges.slice(1)) {
      if (s > curEnd) {
        total += curEnd - curStart + 1;
        [curStart, curEnd] = [s, e];
      } else if (e > curEnd) {
        curEnd = e;
      }
    }
    total += curEnd - curStart + 1;
  }
  return total;
}

interface JscpdSide {
  name: string;
  start: number;
  end: number;
}

/** Both sides of every clone in a jscpd JSON report; `resolve` maps its names to repo paths. */
export function parseJscpd(
  report: { duplicates: { firstFile: JscpdSide; secondFile: JscpdSide }[] },
  resolve: (name: string) => string,
): Instance[] {
  return report.duplicates.flatMap((d) =>
    [d.firstFile, d.secondFile].map((f) => ({ file: resolve(f.name), start: f.start, end: f.end })),
  );
}

const DUPL_LINE = /^(.+?):(\d+)-(\d+): duplicate of (.+?):(\d+)-(\d+)$/;

/** Both sides of every `-plumbing` line from dupl. */
export function parseDupl(text: string): Instance[] {
  const out: Instance[] = [];
  for (const line of text.split('\n')) {
    const m = DUPL_LINE.exec(line);
    if (!m) continue;
    out.push({ file: m[1], start: Number(m[2]), end: Number(m[3]) });
    out.push({ file: m[4], start: Number(m[5]), end: Number(m[6]) });
  }
  return out;
}

/** Metrics measured above their baseline; metrics without a baseline are not compared. */
export function raisedMetrics(baseline: Metrics, measured: Metrics): string[] {
  return Object.keys(measured)
    .filter((k) => k in baseline && measured[k] > baseline[k])
    .sort();
}

/** Baseline with each metric lowered to its measured value; `refused` lists raises. */
export function lowerBaseline(
  baseline: Metrics,
  measured: Metrics,
): { next: Metrics; refused: string[]; changed: boolean } {
  const next: Metrics = { ...baseline };
  const refused = raisedMetrics(baseline, measured);
  let changed = false;
  for (const [k, v] of Object.entries(measured)) {
    if (!(k in baseline) || v < baseline[k]) {
      next[k] = v;
      changed = true;
    }
  }
  return {
    next: Object.fromEntries(Object.entries(next).sort(([a], [b]) => (a < b ? -1 : 1))),
    refused,
    changed,
  };
}

function exemptPaths(): RegExp[] {
  const entries = readJson<{ kind: string; paths?: string[] }[]>(join(TOOL_DIR, 'exemptions.json'));
  return entries
    .filter((e) => e.kind === 'path')
    .flatMap((e) => e.paths ?? [])
    .map((p) => {
      const re = p
        .replace(/[.+^${}()|[\]\\]/g, '\\$&')
        .replace(/\*\*/g, '\0')
        .replace(/\*/g, '[^/]*')
        .replace(/\0/g, '.*');
      return new RegExp(`^${re}$`);
    });
}

interface Scope {
  prod: string[];
  test: string[];
}

function scopeFiles(): Scope {
  const skip = exemptPaths();
  const scope: Scope = { prod: [], test: [] };
  for (const path of git(['ls-files', '-z']).split('\0').filter(Boolean)) {
    const abs = join(ROOT, path);
    if (!existsSync(abs) || skip.some((re) => re.test(path))) continue;
    const head = /\.(?:go|ts|mts|mjs|js|vue)$/.test(path)
      ? readFileSync(abs, 'utf8').split('\n', 5)
      : null;
    const v = classify(path, head, new Set());
    if (v.class === 'prod' || v.class === 'test') scope[v.class].push(path);
  }
  return scope;
}

function run(cmd: string[], input?: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd[0], cmd.slice(1), { cwd: ROOT, stdio: ['pipe', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => {
      out += d;
    });
    child.stderr.on('data', (d) => {
      err += d;
    });
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0
        ? resolve(out)
        : reject(new Error(`${cmd.join(' ')} exited ${code}: ${err.trim()}`)),
    );
    child.stdin.end(input ?? '');
  });
}

async function jscpd(files: string[]): Promise<Instance[]> {
  const jsFiles = files.filter((f) => /\.(?:ts|mts|mjs|js|vue)$/.test(f));
  const dir = mkdtempSync(join(tmpdir(), 'jscpd-'));
  try {
    writeFileSync(join(dir, 'config.json'), '{}');
    await run([
      join(ROOT, 'node_modules', '.bin', 'jscpd'),
      '-c',
      join(dir, 'config.json'),
      '--format',
      'typescript,javascript,vue',
      '--min-tokens',
      String(JSCPD_MIN_TOKENS),
      '--min-lines',
      String(JSCPD_MIN_LINES),
      '--reporters',
      'json',
      '--output',
      dir,
      '--absolute',
      '--silent',
      ...jsFiles,
    ]);
    const known = new Set(jsFiles);
    return parseJscpd(readJson(join(dir, 'jscpd-report.json')), (name) => {
      const path = relative(ROOT, name);
      if (!known.has(path)) throw new Error(`jscpd reported unknown file ${name}`);
      return path;
    });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

async function dupl(files: string[]): Promise<Instance[]> {
  const goFiles = files.filter((f) => f.endsWith('.go'));
  const out = await run(
    ['go', 'tool', 'dupl', '-files', '-plumbing', '-t', String(DUPL_THRESHOLD)],
    goFiles.join('\n'),
  );
  return parseDupl(out);
}

function familyMembers(files: readonly string[]): Map<string, { file: string; start: number }[]> {
  const out = new Map<string, { file: string; start: number }[]>();
  for (const file of files) {
    if (!/\.(?:go|ts|mts|mjs|js|vue)$/.test(file)) continue;
    const units = extractUnits(file, readFileSync(join(ROOT, file), 'utf8'));
    for (const m of matchFamilies(units)) {
      const list = out.get(m.family) ?? [];
      list.push({ file: m.unit.file, start: m.unit.start });
      out.set(m.family, list);
    }
  }
  return out;
}

interface Measured {
  metrics: Metrics;
  instances: Map<string, Instance[]>;
  families: Map<string, { file: string; start: number }[]>;
}

async function measure(): Promise<Measured> {
  const scope = scopeFiles();
  const [tsProd, tsTest, goProd, goTest] = await Promise.all([
    jscpd(scope.prod),
    jscpd(scope.test),
    dupl(scope.prod),
    dupl(scope.test),
  ]);
  const instances = new Map([
    ['ts.prod', tsProd],
    ['ts.test', tsTest],
    ['go.prod', goProd],
    ['go.test', goTest],
  ]);
  const metrics: Metrics = {};
  for (const [k, v] of instances) metrics[k] = unionLines(v);
  const families = familyMembers(scope.prod);
  for (const [id, members] of families) metrics[`family.${id}`] = members.length;
  return { metrics, instances, families };
}

function changedFiles(): Set<string> | null {
  if (!gitOk(['rev-parse', '--verify', 'origin/main'])) return null;
  return new Set(git(['diff', '--name-only', 'origin/main']).split('\n').filter(Boolean));
}

function report(baseline: Metrics, m: Measured, raised: string[]): void {
  const changed = changedFiles();
  for (const k of raised) {
    console.error(`lint:dup: ${k} is ${m.metrics[k]}, baseline ${baseline[k]}`);
    const inst = m.instances.get(k)?.map((i) => ({ ...i, label: `${i.file}:${i.start}-${i.end}` }));
    const fam = m.families
      .get(k.replace(/^family\./, ''))
      ?.map((f) => ({ file: f.file, label: `${f.file}:${f.start}` }));
    const rows = (inst ?? fam ?? []).filter((r) => !changed || changed.has(r.file));
    const shown = (rows.length > 0 ? rows : (inst ?? fam ?? [])).slice(0, SHOWN);
    const scopeNote = changed && rows.length > 0 ? 'in files changed against origin/main' : 'first';
    console.error(`  ${scopeNote}:`);
    for (const r of shown) console.error(`    ${r.label}`);
  }
}

async function main(): Promise<number> {
  const { values: o } = parseArgs({ options: { update: { type: 'boolean', default: false } } });
  const started = Date.now();
  const measured = await measure();
  const stored = existsSync(BASELINE_PATH) ? readJson<Baseline>(BASELINE_PATH) : null;
  const baseline = stored?.metrics ?? {};
  const seconds = ((Date.now() - started) / 1000).toFixed(1);

  if (o.update) {
    const { next, refused, changed } = lowerBaseline(baseline, measured.metrics);
    if (refused.length > 0) {
      report(baseline, measured, refused);
      console.error('lint:dup: refuse to raise a baseline value');
      return 1;
    }
    if (changed || !stored) {
      writeJson(BASELINE_PATH, { base: git(['rev-parse', 'HEAD']).trim(), metrics: next });
      console.log(`lint:dup: baseline written (${seconds}s)`);
    } else console.log(`lint:dup: nothing lower (${seconds}s)`);
    return 0;
  }

  if (!stored) {
    console.error('lint:dup: no baseline, run `bun run lint:dup --update`');
    return 1;
  }
  const raised = raisedMetrics(baseline, measured.metrics);
  if (raised.length > 0) {
    report(baseline, measured, raised);
    return 1;
  }
  const lower = Object.keys(baseline).some((k) => measured.metrics[k] < baseline[k]);
  const unbaselined = Object.keys(measured.metrics).filter((k) => !(k in baseline));
  console.log(`lint:dup: within baseline (${seconds}s)`);
  if (unbaselined.length > 0) console.log(`lint:dup: unbaselined ${unbaselined.join(', ')}`);
  if (lower || unbaselined.length > 0) console.log('lower baseline: bun run lint:dup --update');
  return 0;
}

if (import.meta.main) process.exit(await main());
