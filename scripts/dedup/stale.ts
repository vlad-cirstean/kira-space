#!/usr/bin/env bun
/**
 * Deterministic staleness of capability-map rows: keys, body hashes, snapshot diff and check.
 *   bun scripts/dedup/stale.ts --measure --history <bare repo> --tree <worktree> --shas <file>
 *   bun scripts/dedup/stale.ts --snapshot <tree> --out <meta.json>
 *   bun scripts/dedup/stale.ts --check <tree> --against <meta.json>
 * `--measure` walks the commits in the sha file (oldest first, one `sha` per line) in the tree,
 * which holds a CodeGraph index, and appends one row per commit to testdata/p808/e/units.json, or
 * with `--out <file>` to that file together with a mean and p90 summary of net stale units.
 */
import { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, git, ROOT, readJson, writeJson } from './config';
import { fileUnits, type SkeletonUnit } from './skeleton';

export const SOURCE = /\.(go|ts|mts|vue|sh|sql|css)$/;

export interface FileSnap {
  blob: string;
  /** `path#name~n` to 12-hex body hash. */
  units: Record<string, string>;
}
export type Snapshot = Record<string, FileSnap>;

export interface Diff {
  changed: string[];
  added: string[];
  removed: string[];
  moved: string[];
}

/** Git blob id of file content, so snapshots agree with `git hash-object`. */
export function gitBlob(buf: Buffer): string {
  return createHash('sha1').update(`blob ${buf.length}\0`).update(buf).digest('hex');
}

const collapse = (line: string) => line.replace(/\s+/g, ' ').trim();

/**
 * Whitespace-collapsed body, blank lines dropped; line shifts and reindents do not count. With
 * `name`, its first word on the first line is masked, so a rename alone keeps the hash.
 */
export function bodyHash(
  lines: readonly string[],
  from: number,
  to: number,
  name?: string,
): string {
  const parts = lines
    .slice(from - 1, to)
    .map(collapse)
    .filter((l) => l !== '');
  if (name && parts.length > 0)
    parts[0] = parts[0].replace(new RegExp(`\\b${name.replace(/\W/g, '\\$&')}\\b`), '\0');
  const text = parts.join('\n');
  return createHash('sha1').update(text).digest('hex').slice(0, 12);
}

/** Key `path#name~n`: n counts same-named units of the file in order, never the line. */
export function keyUnits(
  units: readonly SkeletonUnit[],
  lines: readonly string[],
): { key: string; hash: string; line: number; end: number }[] {
  const seen = new Map<string, number>();
  return units.map((u) => {
    const base = `${u.file}#${u.name}`;
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    return {
      key: `${base}~${n}`,
      hash: bodyHash(lines, u.line, u.end, u.name),
      line: u.line,
      end: u.end,
    };
  });
}

/** Rewrites the file part of a key. */
const rekey = (key: string, to: string) => `${to}${key.slice(key.indexOf('#'))}`;

/** Deleted file to added file of equal blob: a move. Input maps path to blob id. */
export function pairMoves(
  old: ReadonlyMap<string, string>,
  next: ReadonlyMap<string, string>,
): Map<string, string> {
  const gone = [...old.keys()].filter((p) => !next.has(p));
  const fresh = [...next.keys()].filter((p) => !old.has(p));
  const moves = new Map<string, string>();
  const taken = new Set<string>();
  for (const from of gone) {
    const to = fresh.find((p) => !taken.has(p) && next.get(p) === old.get(from));
    if (to) {
      moves.set(from, to);
      taken.add(to);
    }
  }
  return moves;
}

/** Diff of two snapshots; a deleted file whose blob equals an added file's is a move. */
export function compareSnapshots(old: Snapshot, next: Snapshot): Diff {
  const out: Diff = { changed: [], added: [], removed: [], moved: [] };
  const blobs = (s: Snapshot) => new Map(Object.entries(s).map(([f, v]) => [f, v.blob]));
  const movedFrom = pairMoves(blobs(old), blobs(next));
  const takenTo = new Set(movedFrom.values());
  for (const [from, to] of movedFrom)
    out.moved.push(...Object.keys(old[from].units).map((k) => rekey(k, to)));
  for (const [path, snap] of Object.entries(old)) {
    if (movedFrom.has(path)) continue;
    const now = next[path];
    for (const [key, hash] of Object.entries(snap.units)) {
      if (!now) out.removed.push(key);
      else if (!(key in now.units)) out.removed.push(key);
      else if (now.units[key] !== hash) out.changed.push(key);
    }
  }
  for (const [path, snap] of Object.entries(next)) {
    if (takenTo.has(path)) continue;
    for (const key of Object.keys(snap.units)) {
      if (!old[path] || !(key in old[path].units)) out.added.push(key);
    }
  }
  return out;
}

interface Hunk {
  file: string;
  os: number;
  oc: number;
  ns: number;
  nc: number;
  removed: string;
  added: string;
}

export function changedRanges(diff: string): Hunk[] {
  const out: Hunk[] = [];
  let file = '';
  let cur: Hunk | null = null;
  for (const l of diff.split('\n')) {
    if (l.startsWith('+++ ')) file = l.slice(4).replace(/^b\//, '');
    else if (l.startsWith('@@')) {
      const m = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(l);
      if (!m) continue;
      cur = {
        file,
        os: +m[1],
        oc: m[2] === undefined ? 1 : +m[2],
        ns: +m[3],
        nc: m[4] === undefined ? 1 : +m[4],
        removed: '',
        added: '',
      };
      out.push(cur);
    } else if (cur && l.startsWith('-') && !l.startsWith('---'))
      cur.removed += `${collapse(l.slice(1))}\n`;
    else if (cur && l.startsWith('+') && !l.startsWith('+++'))
      cur.added += `${collapse(l.slice(1))}\n`;
  }
  return out;
}

const nonBlank = (s: string) =>
  s
    .split('\n')
    .filter((l) => l !== '')
    .join('\n');

export function runCg(tree: string, args: string[]): void {
  const r = Bun.spawnSync(['codegraph', ...args], { cwd: tree, stdout: 'pipe', stderr: 'pipe' });
  if (r.exitCode !== 0) throw new Error(`codegraph ${args.join(' ')}: ${r.stderr.toString()}`);
}

export interface KeyedFile {
  blob: string;
  units: { key: string; hash: string; line: number; end: number }[];
}

/** Units of the given files as they sit in `tree` (index must be synced to that state). */
export function readUnits(
  tree: string,
  files: readonly string[],
  db: Database,
): Map<string, KeyedFile> {
  const indexed = new Set(
    (db.query('select path from files').all() as { path: string }[]).map((r) => r.path),
  );
  const out = new Map<string, KeyedFile>();
  for (const f of files) {
    const abs = join(tree, f);
    if (!existsSync(abs)) continue;
    const text = readFileSync(abs, 'utf8');
    const lines = text.split('\n');
    if (lines[lines.length - 1] === '') lines.pop();
    const blob = gitBlob(Buffer.from(text));
    out.set(f, { blob, units: keyUnits(fileUnits(f, lines, db, indexed), lines) });
  }
  return out;
}

const toSnap = (m: Map<string, KeyedFile>): Snapshot =>
  Object.fromEntries(
    [...m].map(([f, v]) => [
      f,
      { blob: v.blob, units: Object.fromEntries(v.units.map((u) => [u.key, u.hash])) },
    ]),
  );

export interface CommitRow {
  sha: string;
  parent: string;
  files: number;
  changed: number;
  added: number;
  removed: number;
  moved: number;
  required: number;
  covered: number;
  flaggedChanged: number;
  falseFlags: number;
}

function measureCommit(history: string, tree: string, sha: string): CommitRow {
  const parent = git(['rev-parse', `${sha}^`], history).trim();
  const names = git(['diff', '--name-status', '-M', parent, sha], history)
    .split('\n')
    .filter(Boolean)
    .map((l) => l.split('\t'));
  const files = [...new Set(names.flatMap((n) => n.slice(1)))].filter((f) => SOURCE.test(f));
  const checkout = (rev: string) => {
    git(['checkout', '-q', '--detach', rev], tree);
    runCg(tree, ['sync']);
  };
  const read = () => {
    const db = new Database(join(tree, '.codegraph', 'codegraph.db'), { readonly: true });
    try {
      return readUnits(tree, files, db);
    } finally {
      db.close();
    }
  };
  if (git(['rev-parse', 'HEAD'], tree).trim() !== parent) checkout(parent);
  const before = read();
  checkout(sha);
  const after = read();
  const diff = compareSnapshots(toSnap(before), toSnap(after));
  const flagged = new Set([...diff.changed, ...diff.added, ...diff.removed]);
  const hunks = changedRanges(
    git(['diff', '-U0', '-M', parent, sha, '--', ...files], history),
  ).filter((h) => nonBlank(h.removed) !== nonBlank(h.added));
  let required = 0;
  let covered = 0;
  const overlapped = new Set<string>();
  for (const h of hunks) {
    const side = h.nc > 0 ? after.get(h.file) : before.get(h.file);
    const [a, b] = h.nc > 0 ? [h.ns, h.ns + h.nc - 1] : [h.os, h.os + Math.max(h.oc, 1) - 1];
    for (const u of side?.units ?? []) {
      if (u.line > b || u.end < a || overlapped.has(u.key)) continue;
      overlapped.add(u.key);
      required += 1;
      if (flagged.has(u.key)) covered += 1;
    }
  }
  return {
    sha,
    parent,
    files: files.length,
    changed: diff.changed.length,
    added: diff.added.length,
    removed: diff.removed.length,
    moved: diff.moved.length,
    required,
    covered,
    flaggedChanged: diff.changed.length,
    falseFlags: diff.changed.filter((k) => !overlapped.has(k)).length,
  };
}

function withDb<T>(tree: string, fn: (db: Database) => T): T {
  const db = new Database(join(tree, '.codegraph', 'codegraph.db'), { readonly: true });
  try {
    return fn(db);
  } finally {
    db.close();
  }
}

function snapshotTree(tree: string): Snapshot {
  const files = git(['ls-files'], tree)
    .split('\n')
    .filter((f) => SOURCE.test(f));
  return toSnap(withDb(tree, (db) => readUnits(tree, files, db)));
}

/** File blob ids from the working tree, so unstaged edits count. */
function blobs(tree: string): Map<string, string> {
  const files = git(['ls-files'], tree)
    .split('\n')
    .filter((f) => SOURCE.test(f) && existsSync(join(tree, f)));
  return new Map(files.map((f) => [f, gitBlob(readFileSync(join(tree, f)))]));
}

export const percentile = (xs: number[], p: number) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.ceil(p * s.length) - 1)];
};

/** Writes e/results.json from the per-commit rows; `--week` counts source commits in 28 days. */
function summarize(commits28: number): number {
  const rows = readJson<CommitRow[]>(dataPath(ROOT, 'p808', 'e', 'units.json'));
  const stale = rows.map((r) => r.changed + r.added);
  const req = rows.reduce((n, r) => n + r.required, 0);
  const cov = rows.reduce((n, r) => n + r.covered, 0);
  const ff = rows.reduce((n, r) => n + r.falseFlags, 0);
  const ch = rows.reduce((n, r) => n + r.changed, 0);
  const mean = stale.reduce((a, b) => a + b, 0) / rows.length;
  const w = commits28 / 4;
  const check = readJson<Record<string, unknown>>(dataPath(ROOT, 'p808', 'e', 'check.json'));
  const results = {
    commits: rows.length,
    staleDefinition: 'changed + added per commit (removed drop, moved carry over)',
    staleMean: mean,
    staleP90: percentile(stale, 0.9),
    total: {
      changed: ch,
      added: rows.reduce((n, r) => n + r.added, 0),
      removed: rows.reduce((n, r) => n + r.removed, 0),
      moved: rows.reduce((n, r) => n + r.moved, 0),
    },
    recall: req === 0 ? 1 : cov / req,
    required: req,
    covered: cov,
    falseFlagRate: ch === 0 ? 0 : ff / ch,
    falseFlags: ff,
    commitsPerWeek: w,
    entriesPerWeek: mean * w,
    check,
    breakEvenTokensPerEntry: 1_600_000 / (mean * w),
  };
  writeJson(dataPath(ROOT, 'p808', 'e', 'results.json'), results);
  console.log(JSON.stringify(results));
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      measure: { type: 'boolean', default: false },
      history: { type: 'string' },
      tree: { type: 'string' },
      shas: { type: 'string' },
      snapshot: { type: 'string' },
      out: { type: 'string' },
      check: { type: 'string' },
      against: { type: 'string' },
      summarize: { type: 'boolean', default: false },
      week: { type: 'string' },
    },
  });
  if (o.measure) {
    if (!o.history || !o.tree || !o.shas) {
      console.error('stale: --measure needs --history --tree --shas');
      return 2;
    }
    const path = o.out ?? dataPath(ROOT, 'p808', 'e', 'units.json');
    const saved = existsSync(path) ? readJson<CommitRow[] | { commits: CommitRow[] }>(path) : [];
    const rows: CommitRow[] = Array.isArray(saved) ? saved : saved.commits;
    const done = new Set(rows.map((r) => r.sha));
    const save = () => {
      if (!o.out) return writeJson(path, rows);
      const net = rows.map((r) => r.changed + r.added);
      writeJson(path, {
        commits: rows,
        summary: {
          commits: rows.length,
          definition: 'net changed + added units per commit (one squash commit per chapter)',
          mean: net.reduce((a, b) => a + b, 0) / Math.max(1, net.length),
          p90: net.length > 0 ? percentile(net, 0.9) : 0,
        },
      });
    };
    for (const sha of readFileSync(o.shas, 'utf8').split('\n').filter(Boolean)) {
      if (done.has(sha)) continue;
      const row = measureCommit(o.history, o.tree, sha);
      rows.push(row);
      save();
      console.log(JSON.stringify(row));
    }
    return 0;
  }
  if (o.snapshot && o.out) {
    const snap = snapshotTree(o.snapshot);
    writeJson(o.out, snap);
    console.log(`stale: ${Object.keys(snap).length} files`);
    return 0;
  }
  if (o.check && o.against) {
    const t0 = performance.now();
    const meta = readJson<Snapshot>(o.against);
    const now = blobs(o.check);
    const dirty = [...now].filter(([f, b]) => meta[f]?.blob !== b).map(([f]) => f);
    const gone = Object.keys(meta).filter((f) => !now.has(f));
    const t1 = performance.now();
    if (dirty.length > 0) runCg(o.check, ['sync']);
    const t2 = performance.now();
    const next = toSnap(withDb(o.check, (db) => readUnits(o.check as string, dirty, db)));
    const old = Object.fromEntries(
      Object.entries(meta).filter(([f]) => dirty.includes(f) || gone.includes(f)),
    );
    const d = compareSnapshots(old, next);
    const t3 = performance.now();
    console.log(
      JSON.stringify({
        dirtyFiles: dirty.length + gone.length,
        stale: d.changed.length + d.added.length + d.removed.length,
        hashMs: Math.round(t1 - t0),
        syncMs: Math.round(t2 - t1),
        unitsMs: Math.round(t3 - t2),
        totalMs: Math.round(t3 - t0),
      }),
    );
    return 0;
  }
  if (o.summarize) return summarize(Number(o.week ?? 0));
  console.error('stale: pass --measure, --snapshot, --check or --summarize');
  return 2;
}

if (import.meta.main) process.exit(main());
