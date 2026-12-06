#!/usr/bin/env bun
/**
 * Search of the committed capability index: FTS5 (`porter unicode61`) bm25 plus local embeddings,
 * fused by reciprocal rank.
 *   bun run dup:find <words...> [--limit 10] [--json] [--fts|--semantic] [--dir <index dir>]
 * One token without spaces (an identifier) runs FTS only; plain words run both arms, FTS top 30 and
 * embedding top 30 fused with k = 60. Prints per hit the label, symbol, location and description,
 * then sibling rows, guards that touch the words, and a stale-index note.
 * The pool holds symbol rows and flow rows (an entry plus the helpers it drives); a flow hit means
 * behavior spread over several helpers. `--kind symbol|flow` narrows the pool.
 * Harness modes (kept for retrieval.ts and replay.ts):
 *   bun scripts/dedup/find.ts --build <tree> --out <dir> [--layer map|stub]
 *   bun scripts/dedup/find.ts --index <dir> <words...>
 * `--build` indexes every source unit of the tree (stub rows from CodeGraph: name words, signature,
 * first doc sentence, path words); layer `map` replaces rows of mapped symbols with AI rows (label,
 * behavior, edge text), taken from the inventory records. Index lives in <dir>/index.sqlite.
 */
import { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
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
  type Index,
  type Row as IndexRow,
  indexSha,
  pairRecords,
  readIndex,
  rowKeys,
  SKIP_PATH,
  scanTree,
} from './capindex';
import { git, ROOT } from './config';
import { FAMILIES } from './families';
import { composeFlowText, indexTexts } from './flows';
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

export type Kind = 'symbol' | 'flow';

/** One searchable row: an index symbol row or a flow. */
export interface PoolRow {
  kind: Kind;
  /** Row key `file#symbol~n`; a flow's key is its entry's. */
  key: string;
  file: string;
  symbol: string;
  line: number;
  label: string;
  desc: string;
  /** Flow: member symbol names. */
  members: string[];
  /** Flow: row keys of the entry and its members. */
  covers: string[];
  /** Symbol: entry names of up to three flows it is a member of. */
  flows: string[];
}

interface FtsText {
  label: string;
  words: string;
  desc: string;
  path: string;
}

const FLOWS_SHOWN = 3;

/** Pool rows (symbols first, flows after) with their FTS columns. */
export function poolOf(index: Index): { rows: PoolRow[]; fts: FtsText[] } {
  const keys = rowKeys(index.rows);
  const at = new Map(keys.map((k, i) => [k, index.rows[i]]));
  const heldBy = new Map<string, string[]>();
  const rows: PoolRow[] = index.rows.map((r, i) => ({
    kind: 'symbol',
    key: keys[i],
    file: r.file,
    symbol: r.symbol,
    line: r.line,
    label: r.label,
    desc: r.desc,
    members: [],
    covers: [],
    flows: [],
  }));
  const fts: FtsText[] = index.rows.map((r) => ({
    label: r.label === '-' ? '' : splitWords(r.label).join(' '),
    words: splitWords(r.symbol).join(' '),
    desc: r.desc,
    path: splitWords(r.file).join(' '),
  }));
  for (const f of index.flows) {
    const t = composeFlowText(f, (k) => at.get(k));
    const entry = at.get(f.entry);
    if (!t || !entry) continue;
    const members = f.members.flatMap((m) => at.get(m)?.symbol ?? []);
    for (const m of f.members) heldBy.set(m, [...(heldBy.get(m) ?? []), entry.symbol]);
    rows.push({
      kind: 'flow',
      key: f.entry,
      file: entry.file,
      symbol: entry.symbol,
      line: entry.line,
      label: t.label,
      desc: t.desc,
      members,
      covers: [f.entry, ...f.members],
      flows: [],
    });
    fts.push({
      label: t.label === '-' ? '' : splitWords(t.label).join(' '),
      words: t.words,
      desc: t.fullDesc,
      path: splitWords(entry.file.slice(0, Math.max(0, entry.file.lastIndexOf('/')))).join(' '),
    });
  }
  keys.forEach((k, i) => {
    rows[i].flows = (heldBy.get(k) ?? []).slice(0, FLOWS_SHOWN);
  });
  return { rows, fts };
}

/** FTS5 database of the pool in the shared cache, rebuilt when its texts change. */
function openFts(sha: string, fts: readonly FtsText[]): Database {
  const root = storeRoot();
  mkdirSync(root, { recursive: true });
  const name = `find-${sha.slice(0, 12)}.sqlite`;
  const path = join(root, name);
  if (!existsSync(path)) {
    const tmp = `${path}.${process.pid}.tmp`;
    rmSync(tmp, { force: true });
    const db = new Database(tmp);
    db.run(
      "create virtual table i using fts5(label, words, description, path, rid unindexed, tokenize='porter unicode61')",
    );
    const ins = db.prepare('insert into i values (?, ?, ?, ?, ?)');
    db.transaction(() => {
      fts.forEach((t, k) => {
        ins.run(t.label, t.words, t.desc, t.path, k);
      });
    })();
    db.close();
    renameSync(tmp, path);
    const old = readdirSync(root)
      .filter((n) => /^find-[0-9a-f]+\.sqlite$/.test(n) && n !== name)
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
  rows: readonly PoolRow[];
  /** Ranked pool indexes for a query; `note` says why the semantic arm did not run. */
  rank: (text: string, mode?: Mode, limit?: number, kind?: Kind) => { ids: number[]; note: string };
  /** Embeds all given queries in one process, so `rank` never spawns one per query. */
  prepare: (queries: readonly string[]) => void;
}

interface FinderOptions {
  /** Index directory: its files key the FTS cache; without it the pool texts do. */
  dir?: string;
  /** Cap on vectors embedded on the fly. */
  maxInline?: number;
}

/** Search over an index. */
export function createFinder(index: Index, o: FinderOptions = {}): Finder {
  const maxInline = o.maxInline ?? MAX_INLINE;
  const pool = poolOf(index);
  const symbols = index.rows.length;
  const sha = o.dir
    ? indexSha(o.dir)
    : createHash('sha1').update(JSON.stringify(pool.fts)).digest('hex');
  const db = openFts(sha, pool.fts);
  const match = db.prepare(
    'select rid from i where i match ? and rid >= ? and rid < ? order by bm25(i, 3, 2, 1, 0.5) limit ?',
  );
  const span = (kind?: Kind): [number, number] =>
    kind === 'symbol'
      ? [0, symbols]
      : kind === 'flow'
        ? [symbols, pool.rows.length]
        : [0, pool.rows.length];
  const texts = indexTexts(index);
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
    const symbolVecs = hashes.map((h) => have.get(h) as Float32Array);
    const at = new Map(pool.rows.slice(0, symbols).map((r, i) => [r.key, i]));
    const flowVecs = pool.rows.slice(symbols).map((r) => {
      const sum = new Float32Array(symbolVecs[0].length);
      for (const k of r.covers) {
        const v = symbolVecs[at.get(k) ?? -1];
        if (v) for (let d = 0; d < sum.length; d++) sum[d] += v[d];
      }
      const norm = Math.sqrt(dot(sum, sum)) || 1;
      return sum.map((x) => x / norm);
    });
    rowVecs = [...symbolVecs, ...flowVecs];
    return rowVecs;
  };
  const fts = (text: string, limit: number, kind?: Kind): number[] => {
    const words = expandWords(text);
    if (words.length === 0) return [];
    const q = words.map((w) => `"${w}"`).join(' OR ');
    const [lo, hi] = span(kind);
    return (match.all(q, lo, hi, limit) as { rid: number }[]).map((r) => r.rid);
  };
  const semantic = (text: string, limit: number, kind?: Kind): number[] | null => {
    const vecs = prepareRows();
    if (!vecs) return null;
    let q = queryVecs.get(text);
    if (!q) {
      q = new Float32Array(embedTexts([text])[0]);
      queryVecs.set(text, q);
    }
    const qv = q;
    const [lo, hi] = span(kind);
    return vecs
      .map((v, i) => ({ i, s: i >= lo && i < hi ? dot(v, qv) : Number.NEGATIVE_INFINITY }))
      .sort((a, b) => b.s - a.s)
      .slice(0, Math.min(limit, hi - lo))
      .map((x) => x.i);
  };
  return {
    rows: pool.rows,
    prepare(queries) {
      if (!prepareRows()) return;
      const todo = [...new Set(queries)].filter((t) => !queryVecs.has(t));
      const vecs = embedTexts(todo);
      todo.forEach((t, k) => {
        queryVecs.set(t, new Float32Array(vecs[k]));
      });
    },
    rank(text, mode = 'auto', limit = ARM, kind) {
      const useBoth = mode === 'semantic' || (mode === 'auto' && !isIdentifier(text));
      if (!useBoth) return { ids: fts(text, limit, kind), note: '' };
      const sem = semantic(text, limit, kind);
      if (!sem) return { ids: fts(text, limit, kind), note: off };
      if (mode === 'semantic') return { ids: sem, note: '' };
      const f = fts(text, ARM, kind).map(String);
      return { ids: fuse([f, sem.slice(0, ARM).map(String)]).map(Number), note: '' };
    },
  };
}

/**
 * Hits in rank order, each flow once: a symbol that is the entry of a hit flow stands for that
 * flow, and a symbol a flow printed before it already holds is dropped.
 */
export function foldHits(ids: readonly number[], pool: readonly PoolRow[]): number[] {
  const flowOf = new Map(ids.filter((i) => pool[i].kind === 'flow').map((i) => [pool[i].key, i]));
  const covered = new Set<string>();
  const out: number[] = [];
  for (const id of ids) {
    const at = pool[id].kind === 'symbol' ? (flowOf.get(pool[id].key) ?? id) : id;
    const r = pool[at];
    if (out.includes(at) || (r.kind === 'symbol' && covered.has(r.key))) continue;
    for (const k of r.covers) covered.add(k);
    out.push(at);
  }
  return out;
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

const KINDS: readonly string[] = ['symbol', 'flow'];

function findMain(positionals: string[], o: Record<string, string | boolean | undefined>): number {
  const text = positionals.join(' ').trim();
  if (text === '') {
    console.error(
      'usage: dup:find <words...> [--limit 10] [--json] [--fts|--semantic] [--kind symbol|flow]',
    );
    return 2;
  }
  if (o.kind !== undefined && !KINDS.includes(String(o.kind))) {
    console.error('find: --kind is symbol or flow');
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
  const finder = createFinder(index, { dir });
  const { ids, note } = finder.rank(text, mode, undefined, o.kind as Kind | undefined);
  const top = foldHits(ids, finder.rows).slice(0, limit);
  const shown = new Set(top);
  const caps = capabilityOf(dir);
  const guards = guardsFor(expandWords(text));
  const d = compareBlobs(index, scanTree(ROOT));
  const stale = d.changed.length + d.added.length + d.removed.length;
  const hits = top.map((id) => ({
    row: finder.rows[id],
    siblings: id < index.rows.length ? siblingsOf(index.rows, index.rows[id], shown, caps) : [],
  }));
  if (o.json) {
    console.log(
      JSON.stringify({
        query: text,
        note,
        hits: hits.map((h) => ({
          kind: h.row.kind,
          label: h.row.label,
          symbol: h.row.symbol,
          file: h.row.file,
          line: h.row.line,
          desc: h.row.desc,
          members: h.row.members,
          flows: h.row.flows,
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
    const r = h.row;
    const place = `${r.file}:${r.line}  ${r.desc}`;
    if (r.kind === 'flow') {
      console.log(`flow  ${r.label}  ${r.symbol}  ${place}`);
      console.log(`  members: ${r.members.join(', ')}`);
      continue;
    }
    console.log(`${r.label}  ${r.symbol}  ${place}`);
    if (r.flows.length > 0) console.log(`  in flows: ${r.flows.join(', ')}`);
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
      kind: { type: 'string' },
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
