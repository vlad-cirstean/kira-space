#!/usr/bin/env bun
/**
 * Duplication ratchet, lower-only. Usage: bun run lint:dup [--update]
 * Metrics, prod and test apart (generated and exemption paths excluded): `ts.*` and `rs.*` jscpd
 * lines in clones, `go.*` dupl lines in clones, `family.<id>` implementation counts (prod only).
 * Fails when a metric is above scripts/dedup/baseline.json (no entry counts as 0); `--update`
 * writes only lowered values and drops an entry no longer measured.
 */
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { parseArgs } from 'node:util';
import { exceptions } from '../checks/gpuiExceptions';
import { type Baseline, lowerBaseline, type Metrics, raisedMetrics } from '../checks/ratchet';
import {
  DUPL_THRESHOLD,
  git,
  gitOk,
  JSCPD_MIN_LINES,
  JSCPD_MIN_TOKENS,
  ROOT,
  readJson,
  runCmd,
  TOOL_DIR,
  writeJson,
} from './config';
import { pathExemptions } from './exempt';
import { extractUnits, matchFamilies } from './families';
import { classify } from './files';

export interface Instance {
  file: string;
  start: number;
  end: number;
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

function exemptPaths(): RegExp[] {
  return pathExemptions().flatMap((e) => e.res);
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
    const head = /\.(?:go|rs|ts|mts|mjs|js|vue)$/.test(path)
      ? readFileSync(abs, 'utf8').split('\n', 5)
      : null;
    const v = classify(path, head, new Set());
    if (v.class === 'prod' || v.class === 'test') scope[v.class].push(path);
  }
  return scope;
}

const run = (cmd: string[], input?: string) => runCmd(cmd, ROOT, { input });

const SCRIPT_FILES = { format: 'typescript,javascript,vue', ext: /\.(?:ts|mts|mjs|js|vue)$/ };
/** One whole `use` item, at any depth: import lists repeat by nature, everything else counts. */
const RUST_USE = String.raw`(?m)^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?use[ \t]+[^;]*;`;
const RUST_FILES = { format: 'rust', ext: /\.rs$/, skip: RUST_USE };

async function jscpd(
  files: string[],
  { format, ext, skip }: { format: string; ext: RegExp; skip?: string },
): Promise<Instance[]> {
  const jsFiles = files.filter((f) => ext.test(f));
  if (jsFiles.length === 0) return [];
  const dir = mkdtempSync(join(tmpdir(), 'jscpd-'));
  try {
    writeFileSync(join(dir, 'config.json'), '{}');
    await run([
      join(ROOT, 'node_modules', '.bin', 'jscpd'),
      '-c',
      join(dir, 'config.json'),
      '--format',
      format,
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
      ...(skip ? ['--ignore-pattern', skip] : []),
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
  const except = exceptions();
  for (const file of files) {
    if (!/\.(?:go|rs|ts|mts|mjs|js|vue)$/.test(file)) continue;
    const units = extractUnits(file, readFileSync(join(ROOT, file), 'utf8'));
    for (const m of matchFamilies(units)) {
      if (except.excepted(m.family, m.unit.file, m.unit.name)) continue;
      const list = out.get(m.family) ?? [];
      list.push({ file: m.unit.file, start: m.unit.start });
      out.set(m.family, list);
    }
  }
  const stale = except.stale((id) => id.startsWith('gpui-'));
  if (stale.length > 0) throw new Error(`exceptions match nothing: ${stale.join(', ')}`);
  return out;
}

interface Measured {
  metrics: Metrics;
  instances: Map<string, Instance[]>;
  families: Map<string, { file: string; start: number }[]>;
}

async function measure(): Promise<Measured> {
  const scope = scopeFiles();
  const [tsProd, tsTest, rsProd, rsTest, goProd, goTest] = await Promise.all([
    jscpd(scope.prod, SCRIPT_FILES),
    jscpd(scope.test, SCRIPT_FILES),
    jscpd(scope.prod, RUST_FILES),
    jscpd(scope.test, RUST_FILES),
    dupl(scope.prod),
    dupl(scope.test),
  ]);
  const instances = new Map([
    ['ts.prod', tsProd],
    ['ts.test', tsTest],
    ['rs.prod', rsProd],
    ['rs.test', rsTest],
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
    console.error(`lint:dup: ${k} is ${m.metrics[k]}, baseline ${baseline[k] ?? 0}`);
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
    // First write has nothing to lower from: adopt the measure as is.
    const { next, refused, changed } = lowerBaseline(baseline, measured.metrics, {
      strictNew: stored !== null,
    });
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
  const raised = raisedMetrics(baseline, measured.metrics, { strictNew: true });
  if (raised.length > 0) {
    report(baseline, measured, raised);
    return 1;
  }
  const lower = Object.keys(baseline).some((k) => (measured.metrics[k] ?? 0) < baseline[k]);
  console.log(`lint:dup: within baseline (${seconds}s)`);
  if (lower) console.log('lower baseline: bun run lint:dup --update');
  return 0;
}

if (import.meta.main) process.exit(await main());
