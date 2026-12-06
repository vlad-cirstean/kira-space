#!/usr/bin/env bun
/**
 * Search of the committed capability index: FTS5 (`porter unicode61`) bm25 plus local embeddings,
 * fused by reciprocal rank.
 *   bun run dup:find <words...> [--limit 10] [--json] [--fts|--semantic] [--dir <index dir>]
 * One token without spaces (an identifier) runs FTS only; plain words run both arms, FTS top 30 and
 * embedding top 30 fused with k = 60. Prints per hit the label, symbol, location and description,
 * then sibling rows, guards that touch the words, and a stale-index note.
 * Harness modes (kept for retrieval.ts and replay.ts):
 *   bun scripts/dedup/find.ts --build <tree> --out <dir> [--layer map|stub]
 *   bun scripts/dedup/find.ts --index <dir> <words...>
 * `--build` indexes every source unit of the tree (stub rows from CodeGraph: name words, signature,
 * first doc sentence, path words); layer `map` replaces rows of mapped symbols with AI rows (label,
 * behavior, edge text), taken from the inventory records. Index lives in <dir>/index.sqlite.
 */
import { Database } from 'bun:sqlite';
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  compareBlobs,
  defaultDir,
  embedText,
  type Index,
  type Row as IndexRow,
  indexSha,
  pairRecords,
  readIndex,
  SKIP_PATH,
  scanTree,
} from './capindex';
import { git, ROOT } from './config';
import { FAMILIES } from './families';
import { conventionRules, uiRules } from './primitives';
import { finalLabel, loadRecords } from './reduce';
import { type InventoryRecord, loadVocabulary } from './schema';
import { fileUnits } from './skeleton';
import { SOURCE } from './stale';
import {
  embedMissing,
  embedTexts,
  installReady,
  loadVectors,
  storeRoot,
  textHash,
} from './vectors';
import { queryWords, splitWords } from './words';

export interface Row {
  id: string;
  file: string;
  line: number;
  name: string;
  label: string;
  words: string;
  sig: string;
  doc: string;
  behavior: string;
  edge: string;
  path: string;
}

export interface Hit {
  id: string;
  file: string;
  line: number;
  name: string;
  label: string;
  behavior: string;
}

const COLS = ['label', 'words', 'sig', 'doc', 'behavior', 'edge', 'path'] as const;
/** bm25 weights: label 3, words 2, sig 1, doc 1, behavior 1, edge 0.5, path 0.5; four unindexed 0.
 * */
const WEIGHTS = [3, 2, 1, 1, 1, 0.5, 0.5, 0, 0, 0, 0];

export function openRows(path: string, rows: readonly Row[]): void {
  mkdirSync(join(path, '..'), { recursive: true });
  rmSync(path, { force: true });
  const db = new Database(path);
  db.run(
    `create virtual table u using fts5(${COLS.join(', ')}, id unindexed, file unindexed, line unindexed, name unindexed, tokenize='porter unicode61')`,
  );
  const ins = db.prepare(`insert into u values (${new Array(11).fill('?').join(',')})`);
  db.transaction(() => {
    for (const r of rows)
      ins.run(
        r.label,
        r.words,
        r.sig,
        r.doc,
        r.behavior,
        r.edge,
        r.path,
        r.id,
        r.file,
        r.line,
        r.name,
      );
  })();
  db.close();
}

export function search(db: Database, text: string, limit = 10): Hit[] {
  const words = queryWords(text);
  if (words.length === 0) return [];
  const match = words.map((w) => `"${w}"`).join(' OR ');
  return db
    .query(
      `select id, file, line, name, label, behavior from u where u match ? order by bm25(u, ${WEIGHTS.join(', ')}) limit ?`,
    )
    .all(match, limit) as Hit[];
}

/** Text embedded or shown for a row. */
export const rowText = (r: Row): string =>
  [r.label || r.name, r.behavior || r.sig, r.doc, r.edge, r.path].filter(Boolean).join('. ');

const firstSentence = (s: string | null): string => (s ?? '').split(/(?<=\.)\s/)[0].slice(0, 200);

/** Source files of a tree in scope: tracked source files outside data and build directories. */
export function treeSource(tree: string): string[] {
  return git(['ls-files', '-z'], tree)
    .split('\0')
    .filter((f) => f && SOURCE.test(f) && !SKIP_PATH.test(f) && !f.endsWith('.d.ts'))
    .sort();
}

interface NodeInfo {
  name: string;
  start_line: number;
  signature: string | null;
  docstring: string | null;
}

export function collectRows(
  tree: string,
  db: Database,
  records: readonly InventoryRecord[],
): Row[] {
  const vocab = loadVocabulary();
  const indexed = new Set(
    (db.query('select path from files').all() as { path: string }[]).map((r) => r.path),
  );
  const nodes = db.query(
    'select name, start_line, signature, docstring from nodes where file_path = ?',
  );
  const out: Row[] = [];
  for (const file of treeSource(tree)) {
    const abs = join(tree, file);
    if (!existsSync(abs)) continue;
    const lines = readFileSync(abs, 'utf8').split('\n');
    const units = fileUnits(file, lines, db, indexed);
    const paired = pairRecords(
      units,
      records.filter((r) => r.file === file),
    );
    const info = new Map(
      (nodes.all(file) as NodeInfo[]).map((n) => [`${n.name}@${n.start_line}`, n]),
    );
    for (const u of units) {
      const ai = paired.get(u.id);
      const n = info.get(`${u.name}@${u.line}`);
      const edge = ai?.edge
        ? Object.values(ai.edge)
            .filter((v) => v && v !== 'none')
            .join(' ')
        : '';
      out.push({
        id: u.id,
        file,
        line: u.line,
        name: u.name,
        label: ai ? splitWords(finalLabel(ai, vocab)).join(' ') : '',
        words: splitWords(u.name).join(' '),
        sig: ai ? '' : (n?.signature ?? ''),
        doc: ai ? '' : firstSentence(n?.docstring ?? null),
        behavior: ai?.behavior ?? '',
        edge,
        path: splitWords(file).join(' '),
      });
    }
  }
  return out;
}

export function buildIndex(tree: string, out: string, layer: 'map' | 'stub'): number {
  const dbPath = join(tree, '.codegraph', 'codegraph.db');
  const db = new Database(dbPath, { readonly: true });
  const rows = collectRows(tree, db, layer === 'map' ? loadRecords() : []);
  openRows(join(out, 'index.sqlite'), rows);
  return rows.length;
}

/** Reciprocal rank fusion, k = 60. */
export function fuse(lists: readonly (readonly string[])[]): string[] {
  const score = new Map<string, number>();
  for (const l of lists)
    for (const [i, k] of l.entries()) score.set(k, (score.get(k) ?? 0) + 1 / (60 + i + 1));
  return [...score].sort(([a, x], [b, y]) => y - x || (a < b ? -1 : 1)).map(([k]) => k);
}

const ARM = 30;
const MAX_INLINE = 500;
const KEEP_CACHES = 3;
export type Mode = 'auto' | 'fts' | 'semantic';

/** One token without spaces is an identifier: FTS only. */
export const isIdentifier = (text: string): boolean => !/\s/.test(text.trim());

/** FTS5 database of the index rows in the shared cache, rebuilt when the index files change. */
function openFts(dir: string, rows: readonly IndexRow[]): Database {
  const root = storeRoot();
  mkdirSync(root, { recursive: true });
  const path = join(root, `find-${indexSha(dir).slice(0, 12)}.sqlite`);
  if (!existsSync(path)) {
    const tmp = `${path}.${process.pid}.tmp`;
    rmSync(tmp, { force: true });
    const db = new Database(tmp);
    db.run(
      "create virtual table i using fts5(label, words, description, path, rid unindexed, tokenize='porter unicode61')",
    );
    const ins = db.prepare('insert into i values (?, ?, ?, ?, ?)');
    db.transaction(() => {
      rows.forEach((r, k) => {
        ins.run(
          r.label === '-' ? '' : splitWords(r.label).join(' '),
          splitWords(r.symbol).join(' '),
          r.desc,
          splitWords(r.file).join(' '),
          k,
        );
      });
    })();
    db.close();
    renameSync(tmp, path);
    const old = readdirSync(root)
      .filter(
        (n) =>
          /^find-[0-9a-f]+\.sqlite$/.test(n) && n !== `find-${indexSha(dir).slice(0, 12)}.sqlite`,
      )
      .map((n) => ({ n, t: statSync(join(root, n)).mtimeMs }))
      .sort((a, b) => b.t - a.t)
      .slice(KEEP_CACHES - 1);
    for (const o of old) rmSync(join(root, o.n), { force: true });
  }
  return new Database(path, { readonly: true });
}

/** Query words plus the canonical verb of each alias word. */
export function expandWords(text: string): string[] {
  const { aliases } = loadVocabulary();
  const words = queryWords(text);
  return [...new Set([...words, ...words.flatMap((w) => (aliases[w] ? [aliases[w]] : []))])];
}

const dot = (a: Float32Array, b: Float32Array) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += a[i] * b[i];
  return s;
};

export interface Finder {
  rows: readonly IndexRow[];
  /** Ranked row indexes for a query; `note` says why the semantic arm did not run. */
  rank: (text: string, mode?: Mode, limit?: number) => { ids: number[]; note: string };
  /** Embeds all given queries in one process, so `rank` never spawns one per query. */
  prepare: (queries: readonly string[]) => void;
}

/** Search over an index directory. `maxInline` caps the vectors embedded on the fly. */
export function createFinder(dir: string, index: Index, maxInline = MAX_INLINE): Finder {
  const db = openFts(dir, index.rows);
  const match = db.prepare(
    'select rid from i where i match ? order by bm25(i, 3, 2, 1, 0.5) limit ?',
  );
  const texts = index.rows.map(embedText);
  const hashes = texts.map(textHash);
  const queryVecs = new Map<string, Float32Array>();
  let rowVecs: Float32Array[] | null = null;
  let off = '';
  const prepareRows = (): Float32Array[] | null => {
    if (rowVecs || off) return rowVecs;
    if (!installReady()) {
      off = 'semantic off: run bun run dup:vectors';
      return null;
    }
    const have = loadVectors();
    const missing = new Set(hashes.filter((h) => !have.has(h))).size;
    if (missing > maxInline) {
      off = 'semantic off: run bun run dup:vectors';
      return null;
    }
    if (missing > 0) embedMissing(texts, have);
    rowVecs = hashes.map((h) => have.get(h) as Float32Array);
    return rowVecs;
  };
  const fts = (text: string, limit: number): number[] => {
    const words = expandWords(text);
    if (words.length === 0) return [];
    const q = words.map((w) => `"${w}"`).join(' OR ');
    return (match.all(q, limit) as { rid: number }[]).map((r) => r.rid);
  };
  const semantic = (text: string, limit: number): number[] | null => {
    const vecs = prepareRows();
    if (!vecs) return null;
    let q = queryVecs.get(text);
    if (!q) {
      q = new Float32Array(embedTexts([text])[0]);
      queryVecs.set(text, q);
    }
    const qv = q;
    return vecs
      .map((v, i) => ({ i, s: dot(v, qv) }))
      .sort((a, b) => b.s - a.s)
      .slice(0, limit)
      .map((x) => x.i);
  };
  return {
    rows: index.rows,
    prepare(queries) {
      if (!prepareRows()) return;
      const todo = [...new Set(queries)].filter((t) => !queryVecs.has(t));
      const vecs = embedTexts(todo);
      todo.forEach((t, k) => {
        queryVecs.set(t, new Float32Array(vecs[k]));
      });
    },
    rank(text, mode = 'auto', limit = ARM) {
      const useBoth = mode === 'semantic' || (mode === 'auto' && !isIdentifier(text));
      if (!useBoth) return { ids: fts(text, limit), note: '' };
      const sem = semantic(text, limit);
      if (!sem) return { ids: fts(text, limit), note: off };
      if (mode === 'semantic') return { ids: sem, note: '' };
      const f = fts(text, ARM).map(String);
      return { ids: fuse([f, sem.slice(0, ARM).map(String)]).map(Number), note: '' };
    },
  };
}

interface Guard {
  id: string;
  text: string;
}

/** Guards, conventions and library families whose text holds a query word. */
export function guardsFor(words: readonly string[]): Guard[] {
  const read = (p: string) =>
    existsSync(join(ROOT, p)) ? readFileSync(join(ROOT, p), 'utf8') : '';
  const wanted = words.filter((w) => w.length >= 3);
  const hit = (text: string) => {
    const have = new Set(splitWords(text));
    return wanted.some((w) => have.has(w));
  };
  const out: Guard[] = [];
  for (const r of uiRules(read('scripts/check-ui-primitives.sh')))
    if (hit(r.message)) out.push({ id: r.id, text: r.message });
  for (const r of conventionRules(read('scripts/check-conventions.ts')))
    if (hit(r.text)) out.push({ id: r.id, text: r.text });
  for (const f of FAMILIES) {
    if (!hit(f.id)) continue;
    const libs = [f.lib?.ts && `ts ${f.lib.ts.source}`, f.lib?.go && `go ${f.lib.go.source}`];
    out.push({
      id: `family ${f.id}`,
      text: `use ${libs.filter(Boolean).join(', ') || 'the shared helper'}`,
    });
  }
  return out.slice(0, 6);
}

const SIBLINGS = 5;

function capabilityOf(dir: string): Map<string, string[]> {
  const path = join(dir, 'capabilities.tsv');
  const out = new Map<string, string[]>();
  if (!existsSync(path)) return out;
  for (const line of readFileSync(path, 'utf8').split('\n').filter(Boolean)) {
    const [, , labels] = line.split('\t');
    const group = labels.split(',');
    for (const l of group) out.set(l, group);
  }
  return out;
}

/** Rows sharing the hit's capability (K-id labels) or `verb.object`, not among the hits. */
export function siblingsOf(
  rows: readonly IndexRow[],
  hit: IndexRow,
  shown: ReadonlySet<number>,
  caps: ReadonlyMap<string, string[]>,
): IndexRow[] {
  if (hit.label === '-') return [];
  const group = new Set(caps.get(hit.label) ?? []);
  const vo = hit.label.split('.').slice(0, 2).join('.');
  const same = (l: string) =>
    group.size > 0 ? group.has(l) : l.split('.').slice(0, 2).join('.') === vo;
  const out: IndexRow[] = [];
  for (const [i, r] of rows.entries()) {
    if (out.length >= SIBLINGS) break;
    if (r !== hit && !shown.has(i) && r.label !== '-' && same(r.label)) out.push(r);
  }
  return out;
}

function findMain(positionals: string[], o: Record<string, string | boolean | undefined>): number {
  const text = positionals.join(' ').trim();
  if (text === '') {
    console.error('usage: dup:find <words...> [--limit 10] [--json] [--fts|--semantic]');
    return 2;
  }
  const dir = resolve(String(o.dir ?? defaultDir()));
  const { index, problems } = readIndex(dir);
  if (problems.length > 0 || index.rows.length === 0) {
    console.error('find: no usable index; run bun run dup:index --check');
    return 1;
  }
  const limit = Number(o.limit ?? 10);
  const mode: Mode = o.fts ? 'fts' : o.semantic ? 'semantic' : 'auto';
  const finder = createFinder(dir, index);
  const { ids, note } = finder.rank(text, mode);
  const top = ids.slice(0, limit);
  const shown = new Set(top);
  const caps = capabilityOf(dir);
  const guards = guardsFor(expandWords(text));
  const d = compareBlobs(index, scanTree(ROOT));
  const stale = d.changed.length + d.added.length + d.removed.length;
  const hits = top.map((id) => ({
    row: index.rows[id],
    siblings: siblingsOf(index.rows, index.rows[id], shown, caps),
  }));
  if (o.json) {
    console.log(
      JSON.stringify({
        query: text,
        note,
        hits: hits.map((h) => ({
          ...h.row,
          siblings: h.siblings.map((s) => `${s.file}:${s.line} ${s.symbol}`),
        })),
        guards,
        stale,
      }),
    );
    return 0;
  }
  if (note) console.log(note);
  if (hits.length === 0) console.log('no hits');
  for (const h of hits) {
    console.log(`${h.row.label}  ${h.row.symbol}  ${h.row.file}:${h.row.line}  ${h.row.desc}`);
    if (h.siblings.length > 0)
      console.log(
        `  siblings: ${h.siblings.map((s) => `${s.symbol} ${s.file}:${s.line}`).join('; ')}`,
      );
  }
  if (guards.length > 0) {
    console.log('guards:');
    for (const g of guards) console.log(`  ${g.id}: ${g.text}`);
  }
  if (stale > 0) console.log(`index stale for ${stale} files; run bun run dup:map:refresh`);
  return 0;
}

function main(): number {
  const { values: o, positionals } = parseArgs({
    options: {
      build: { type: 'string' },
      out: { type: 'string' },
      layer: { type: 'string', default: 'map' },
      index: { type: 'string' },
      dir: { type: 'string' },
      limit: { type: 'string' },
      json: { type: 'boolean', default: false },
      fts: { type: 'boolean', default: false },
      semantic: { type: 'boolean', default: false },
    },
    allowPositionals: true,
  });
  if (o.build) {
    if (!o.out) return 2;
    const n = buildIndex(resolve(o.build), resolve(o.out), o.layer === 'stub' ? 'stub' : 'map');
    console.log(`find: ${n} rows in ${o.out}`);
    return 0;
  }
  if (o.index) {
    const db = new Database(join(resolve(o.index), 'index.sqlite'), { readonly: true });
    for (const h of search(db, positionals.join(' '))) {
      const what = h.label ? `${h.label}: ${h.behavior}` : '';
      console.log(`${h.file}:${h.line} ${h.name}${what ? `  ${what}` : ''}`);
    }
    return 0;
  }
  return findMain(positionals, o);
}

if (import.meta.main) process.exit(main());
