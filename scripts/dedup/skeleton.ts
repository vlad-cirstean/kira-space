#!/usr/bin/env bun
/**
 * Mechanical symbol skeleton per slice, from a CodeGraph index plus regex units.
 * Usage: bun scripts/dedup/skeleton.ts (--all | --slice <id>...) [--db <codegraph.db>] [--check]
 * The index must be built from the manifest base (a worktree detached there); `--check` only
 * compares the index file set to the slice files. Writes testdata/skeleton/<slice>.json.
 */
import { Database } from 'bun:sqlite';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, git, INDEXED_LANGS, langOf, ROOT, readBlobs, readJson } from './config';
import type { Manifest, Slice } from './manifest';

export type SkeletonKind =
  | 'function'
  | 'method'
  | 'component'
  | 'class'
  | 'store'
  | 'shell-fn'
  | 'ci-job'
  | 'sql-file'
  | 'css-file'
  | 'file';

export interface SkeletonUnit {
  id: string;
  file: string;
  line: number;
  end: number;
  kind: SkeletonKind;
  name: string;
}

// CodeGraph skips `build` directories; their files become one `file` unit each.
const INDEX_GAP = /(?:^|\/)build\//;
const INDEX_KINDS = ['function', 'method', 'component', 'class'];
const STORE_RE = /defineStore\(/;
const SHELL_FN = /^(\s*)(\w+)\s*\(\)\s*\{/;
const JOB_KEY = /^ {2}([\w-]+):\s*(?:#.*)?$/;

function mainCheckoutDb(): string | undefined {
  const first = git(['worktree', 'list', '--porcelain'])
    .split('\n')
    .find((l) => l.startsWith('worktree '));
  return first ? join(first.slice(9), '.codegraph', 'codegraph.db') : undefined;
}

/** `strict`: exactly the given path, no main-checkout fallback; a missing db names the fix. */
export function openIndex(explicit: string | undefined, opts: { strict?: boolean } = {}): Database {
  if (opts.strict) {
    const p = resolve(explicit ?? join(ROOT, '.codegraph', 'codegraph.db'));
    if (!existsSync(p))
      throw new Error(`no CodeGraph index at ${p}; run sh scripts/codegraph-setup.sh`);
    return new Database(p, { readonly: true });
  }
  let path = resolve(
    explicit ?? process.env.CODEGRAPH_DB ?? join(ROOT, '.codegraph', 'codegraph.db'),
  );
  if (!explicit && !process.env.CODEGRAPH_DB && !existsSync(path)) path = mainCheckoutDb() ?? path;
  if (!existsSync(path)) throw new Error(`no CodeGraph index at ${path}; pass --db`);
  return new Database(path, { readonly: true });
}

/** Slice files in indexed languages that the index lacks, and indexed files in no slice. */
export function indexProblems(
  indexed: ReadonlySet<string>,
  sliceFiles: readonly string[],
  allSlices: boolean,
  excluded: ReadonlySet<string>,
): string[] {
  const problems: string[] = [];
  const scope = new Set(sliceFiles.filter((f) => INDEXED_LANGS.has(langOf(f))));
  for (const f of [...scope].sort()) {
    if (!indexed.has(f) && !INDEX_GAP.test(f)) {
      problems.push(`${f}: slice file missing from the index`);
    }
  }
  if (allSlices) {
    for (const f of [...indexed].sort()) {
      if (INDEXED_LANGS.has(langOf(f)) && !scope.has(f) && !excluded.has(f)) {
        problems.push(`${f}: indexed, in no slice or exclusion`);
      }
    }
  }
  return problems;
}

function lastNonBlank(lines: readonly string[], from: number, to: number): number {
  let end = to;
  while (end > from && lines[end - 1].trim() === '') end -= 1;
  return end;
}

export function shellUnits(file: string, lines: readonly string[]): SkeletonUnit[] {
  const out: SkeletonUnit[] = [];
  lines.forEach((text, i) => {
    const m = SHELL_FN.exec(text);
    if (!m) return;
    let end = lines.length;
    for (let j = i + 1; j < lines.length; j++) {
      if (lines[j] === `${m[1]}}`) {
        end = j + 1;
        break;
      }
    }
    out.push({ id: '', file, line: i + 1, end, kind: 'shell-fn', name: m[2] });
  });
  return out;
}

export function ciJobUnits(file: string, lines: readonly string[]): SkeletonUnit[] {
  const jobs = lines.findIndex((l) => /^jobs:\s*(?:#.*)?$/.test(l));
  if (jobs < 0) return [];
  const starts: { name: string; at: number }[] = [];
  let stop = lines.length;
  for (let i = jobs + 1; i < lines.length; i++) {
    const m = JOB_KEY.exec(lines[i]);
    if (m) starts.push({ name: m[1], at: i });
    else if (/^\S/.test(lines[i]) && !lines[i].startsWith('#')) {
      stop = i;
      break;
    }
  }
  return starts.map((s, k) => ({
    id: '',
    file,
    line: s.at + 1,
    end: lastNonBlank(lines, s.at + 1, starts[k + 1]?.at ?? stop),
    kind: 'ci-job' as const,
    name: s.name,
  }));
}

function fileUnit(file: string, lines: readonly string[], kind: SkeletonKind): SkeletonUnit {
  return { id: '', file, line: 1, end: Math.max(1, lines.length), kind, name: basename(file) };
}

/** Regex or whole-file units for files CodeGraph does not index (or skipped: `isIndexed` false). */
export function regexUnits(
  file: string,
  lines: readonly string[],
  isIndexed: boolean,
): SkeletonUnit[] {
  const lang = langOf(file);
  if (INDEXED_LANGS.has(lang)) {
    if (/^\.github\/workflows\/[^/]+\.ya?ml$/.test(file)) return ciJobUnits(file, lines);
    return isIndexed ? [] : [fileUnit(file, lines, 'file')];
  }
  if (lang === 'sql') return [fileUnit(file, lines, 'sql-file')];
  if (lang === 'css') return [fileUnit(file, lines, 'css-file')];
  if (lang === 'shell') {
    const fns = shellUnits(file, lines);
    return fns.length > 0 ? fns : [fileUnit(file, lines, 'file')];
  }
  return [fileUnit(file, lines, 'file')];
}

/** `<file>#<name>@<line>`; repeats of one id get `~2`, `~3` in line order. */
export function assignIds(units: SkeletonUnit[]): SkeletonUnit[] {
  const seen = new Map<string, number>();
  return units.map((u) => {
    const base = `${u.file}#${u.name}@${u.line}`;
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    return { ...u, id: n === 1 ? base : `${base}~${n}` };
  });
}

interface NodeRow {
  kind: string;
  name: string;
  file_path: string;
  start_line: number;
  end_line: number;
}

/** Units of one file: index nodes plus regex or whole-file units, ids assigned. */
export function fileUnits(
  file: string,
  lines: readonly string[],
  db: Database,
  indexed: ReadonlySet<string>,
): SkeletonUnit[] {
  const units: SkeletonUnit[] = [];
  const isIndexed = indexed.has(file);
  if (isIndexed && INDEXED_LANGS.has(langOf(file))) {
    const query = db.query(
      `select kind, name, file_path, start_line, end_line from nodes
     where file_path = ? and kind in ('function','method','component','class','variable','constant')
     order by start_line, start_column, end_line desc, name`,
    );
    for (const n of query.all(file) as NodeRow[]) {
      // Stores are `constant` nodes in current indexes, `variable` in older ones.
      const isStore = n.kind === 'variable' || n.kind === 'constant';
      if (isStore && !STORE_RE.test(lines[n.start_line - 1] ?? '')) continue;
      if (!isStore && !INDEX_KINDS.includes(n.kind)) continue;
      units.push({
        id: '',
        file,
        line: n.start_line,
        // CodeGraph ends .vue/.astro components one past the last line.
        end: Math.min(n.end_line, Math.max(n.start_line, lines.length)),
        kind: isStore ? 'store' : (n.kind as SkeletonKind),
        name: n.name,
      });
    }
  }
  units.push(...regexUnits(file, lines, isIndexed));
  return assignIds(units);
}

function sliceSkeleton(
  slice: Slice,
  db: Database,
  indexed: ReadonlySet<string>,
  text: (file: string) => string[],
): SkeletonUnit[] {
  return slice.files.flatMap((file) => fileUnits(file, text(file), db, indexed));
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      all: { type: 'boolean', default: false },
      slice: { type: 'string', multiple: true },
      db: { type: 'string' },
      check: { type: 'boolean', default: false },
    },
  });
  const m = readJson<Manifest>(dataPath(ROOT, 'manifest.json'));
  const wanted = o.all ? m.slices : m.slices.filter((s) => o.slice?.includes(s.id));
  if (wanted.length === 0) {
    console.error('skeleton: pass --all or --slice <id>');
    return 2;
  }
  const db = openIndex(o.db);
  const indexed = new Set(
    (db.query('select path from files').all() as { path: string }[]).map((r) => r.path),
  );
  const excluded = new Set(m.excluded.map((e) => e.path));
  const problems = indexProblems(
    indexed,
    wanted.flatMap((s) => s.files),
    wanted.length === m.slices.length,
    excluded,
  );
  for (const p of problems) console.error(`skeleton: ${p}`);
  if (problems.length > 0) return 1;
  if (o.check) {
    console.log(`skeleton: index matches ${wanted.length} slices`);
    return 0;
  }
  let total = 0;
  for (const slice of wanted) {
    const blobs = readBlobs(m.base, slice.files);
    const text = (f: string) => {
      const lines = (blobs.get(f)?.toString('utf8') ?? '').split('\n');
      if (lines[lines.length - 1] === '') lines.pop();
      return lines;
    };
    const units = sliceSkeleton(slice, db, indexed, text);
    const path = dataPath(ROOT, 'skeleton', `${slice.id}.json`);
    mkdirSync(dirname(path), { recursive: true });
    // One unit per line keeps the committed diff small.
    writeFileSync(path, `[\n${units.map((u) => JSON.stringify(u)).join(',\n')}\n]\n`);
    total += units.length;
    console.log(`skeleton: ${slice.id} ${units.length} units`);
  }
  console.log(`skeleton: ${total} units in ${wanted.length} slices`);
  return 0;
}

if (import.meta.main) process.exit(main());
