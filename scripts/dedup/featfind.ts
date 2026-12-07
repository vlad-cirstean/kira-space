#!/usr/bin/env bun
/**
 * Search of the feature map: FTS5 (`porter unicode61`) bm25 plus local embeddings, fused by
 * reciprocal rank.
 *   bun run dup:find <words...> [--limit 10] [--json] [--fts|--semantic]
 * The pool holds one row per feature and per module (`poolTexts`). One token without spaces (an
 * identifier) or `--fts` runs FTS only; plain words also run the embedding arm when the vector
 * install exists. Feature hits print first (seam, live consumers, parallel implementers), then
 * module hits, then guards that touch the words and a stale-map note. Consumers and hand-rolled
 * copies are computed live from imports and `families.ts`, never stored.
 */
import { Database } from 'bun:sqlite';
import { parseArgs } from 'node:util';
import { ROOT } from './config';
import { extractUnits, matchFamilies } from './families';
import {
  compare,
  type FeatRow,
  type MapData,
  ownersOf,
  type PoolRow,
  poolTexts,
  readMap,
} from './featmap';
import { type Module, type Scan, scanSource, treeSource } from './featscan';
import { fuse, type Guard, guardsFor, isIdentifier } from './search';
import { embedMissing, embedTexts, installReady, loadVectors, textHash } from './vectors';
import { queryWords, splitWords } from './words';

const ARM = 30;
const MAX_FEATURES = 5;
const MAX_INLINE = 500;
const OFF = 'semantic off: run bun run dup:vectors';
type Mode = 'auto' | 'fts' | 'semantic';

const dirsOf = (field: string): string[] => (field === '-' ? [] : field.split('|'));
const words = (t: string) => splitWords(t).join(' ');

const dot = (a: Float32Array, b: Float32Array) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += a[i] * b[i];
  return s;
};

/** Ranked pool indexes for a query; `note` says why the semantic arm did not run. */
export function rank(
  rows: readonly PoolRow[],
  text: string,
  mode: Mode,
): { ids: number[]; note: string } {
  const db = new Database(':memory:');
  db.run("create virtual table i using fts5(head, body, path, tokenize = 'porter unicode61')");
  const ins = db.prepare('insert into i(rowid, head, body, path) values (?, ?, ?, ?)');
  db.transaction(() => {
    for (const [k, r] of rows.entries()) ins.run(k, words(r.head), words(r.body), r.path);
  })();
  const terms = queryWords(text);
  const fts = (limit: number): number[] => {
    if (terms.length === 0) return [];
    const q = terms.map((w) => `"${w}"`).join(' OR ');
    return (
      db
        .query('select rowid from i where i match ? order by bm25(i, 3, 1, 0.5) limit ?')
        .all(q, limit) as { rowid: number }[]
    ).map((r) => r.rowid);
  };
  const semantic = (): number[] | null => {
    const texts = rows.map((r) => r.text);
    const hashes = texts.map(textHash);
    const have = loadVectors();
    if (new Set(hashes.filter((h) => !have.has(h))).size > MAX_INLINE) return null;
    embedMissing(texts, have);
    const q = new Float32Array(embedTexts([text])[0]);
    return hashes
      .map((h, i) => ({ i, s: dot(have.get(h) as Float32Array, q) }))
      .sort((a, b) => b.s - a.s)
      .slice(0, ARM)
      .map((x) => x.i);
  };
  try {
    const both = mode === 'semantic' || (mode === 'auto' && !isIdentifier(text));
    if (!both) return { ids: fts(ARM), note: '' };
    const sem = installReady() ? semantic() : null;
    if (!sem) return { ids: fts(ARM), note: OFF };
    if (mode === 'semantic') return { ids: sem, note: '' };
    return { ids: fuse([fts(ARM).map(String), sem.map(String)]).map(Number), note: '' };
  } finally {
    db.close();
  }
}

// Live facts.

interface Consumers {
  total: number;
  top: string[];
}

function consumersOf(f: FeatRow, scan: Scan): Consumers {
  const seam = dirsOf(f.seam);
  const dirs = seam.filter((d) => !d.startsWith('lib:'));
  const hits = new Map<string, number>();
  for (const m of scan.modules.values()) {
    if (dirs.includes(m.dir)) continue;
    const n = dirs.reduce((a, d) => a + (m.imports.get(d) ?? 0), 0);
    const adopts =
      seam.some((d) => d.startsWith('lib:')) && f.family !== '-' && m.adopts.includes(f.family);
    if (n > 0 || adopts) hits.set(m.dir, n);
  }
  const sorted = [...hits].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1));
  return { total: sorted.length, top: sorted.slice(0, 5).map(([d]) => d) };
}

function handRolled(f: FeatRow, scan: Scan, read: (m: Module) => Map<string, string>): string[] {
  if (f.family === '-') return [];
  const skip = new Set([...dirsOf(f.seam), ...dirsOf(f.impl)]);
  const out: string[] = [];
  for (const m of scan.modules.values()) {
    if (skip.has(m.dir)) continue;
    let n = 0;
    for (const [file, text] of read(m))
      n += matchFamilies(extractUnits(file, text)).filter(
        (x) => x.family === f.family && x.handRolled,
      ).length;
    if (n > 0) out.push(`${m.dir} (${n} hand-rolled)`);
  }
  return out;
}

const some = (xs: readonly string[], n: number) =>
  xs.length > n ? `${xs.slice(0, n).join('; ')}; +${xs.length - n}` : xs.join('; ');

interface FeatureHit {
  id: string;
  status: string;
  seam: string;
  family: string;
  name: string;
  contract: string;
  consumers: Consumers;
  parallel: string[];
}

interface ModuleHit {
  dir: string;
  lang: string;
  text: string;
  seamOf: string[];
  implOf: { id: string; seam: string }[];
}

function statusLine(f: FeatureHit): string {
  if (f.status === 'distinct') return `judged distinct: ${f.contract}`;
  if (f.status === 'unreviewed')
    return 'unreviewed lead: open it with codegraph_explore before reuse or new code';
  if (f.status === 'open')
    return `no adopted seam yet: extend ${f.seam === '-' ? 'the named seam' : f.seam}, never add another copy`;
  return '';
}

function printFeature(f: FeatureHit): void {
  console.log(`feature ${f.id} [${f.status}]  ${f.name}: ${f.contract}`);
  console.log(`  seam: ${f.seam}  family: ${f.family}`);
  const c = f.consumers;
  console.log(
    `  consumers: ${c.total} modules${c.total > 0 ? ` (${c.top.join(', ')}${c.total > c.top.length ? `, +${c.total - c.top.length}` : ''})` : ''}`,
  );
  if (f.parallel.length > 0) console.log(`  parallel: ${some(f.parallel, 6)}`);
  const s = statusLine(f);
  if (s) console.log(`  ${s}`);
}

function printModule(m: ModuleHit): void {
  console.log(`module ${m.dir}  ${m.lang}  ${m.text}`);
  if (m.seamOf.length > 0) console.log(`  seam of: ${m.seamOf.join(', ')}`);
  for (const i of m.implOf)
    console.log(
      i.seam === '-'
        ? `  implements ${i.id}, no seam yet`
        : `  implements ${i.id} outside its seam ${i.seam}`,
    );
}

function modText(m: Module, resp: string): string {
  if (m.doc) return m.doc;
  if (resp.length > 1) return resp;
  return m.exports.slice(0, 6).join(' ') || '-';
}

function findMain(text: string, o: Record<string, string | boolean | undefined>): number {
  const map = readMap();
  const unreadable = () => {
    console.error('find: feature map unreadable; run bun run dup:features --check');
    return 1;
  };
  if (map.problems.length > 0) return unreadable();
  const src = treeSource(ROOT);
  const scan = scanSource(src);
  const live = [...scan.modules.values()];
  const stale = compare(map.modules, live, map.features, ownersOf(live)).problems.length;
  const mode: Mode = o.fts ? 'fts' : o.semantic ? 'semantic' : 'auto';
  const limit = Number(o.limit ?? 10);
  const pool = poolTexts(map as MapData, scan.modules);
  const { ids, note } = rank(pool, text, mode);
  const hitRows = ids.map((i) => pool[i]);
  const fHits = hitRows.filter((r) => r.kind === 'feature').slice(0, MAX_FEATURES);
  const mHits = hitRows
    .filter((r) => r.kind === 'module')
    .slice(0, Math.max(0, limit - fHits.length));
  const byId = new Map(map.features.map((f) => [f.id, f]));
  const cache = new Map<string, Map<string, string>>();
  const read = (m: Module) => {
    let t = cache.get(m.dir);
    if (!t) {
      t = src.read(m.files);
      cache.set(m.dir, t);
    }
    return t;
  };
  const features: FeatureHit[] = fHits.map((r) => {
    const f = byId.get(r.key) as FeatRow;
    const parallel = [
      ...dirsOf(f.impl).map((d) => `${d} (listed)`),
      ...handRolled(f, scan, read).filter((p) => !dirsOf(f.impl).includes(p.split(' ')[0])),
    ];
    return {
      id: f.id,
      status: f.status,
      seam: f.seam,
      family: f.family,
      name: f.name,
      contract: f.contract,
      consumers: consumersOf(f, scan),
      parallel,
    };
  });
  const respOf = new Map(map.modules.map((m) => [m.dir, m.resp]));
  const modules: ModuleHit[] = mHits.map((r) => {
    const m = scan.modules.get(r.key) as Module;
    return {
      dir: m.dir,
      lang: m.lang,
      text: modText(m, respOf.get(m.dir) ?? '-'),
      seamOf: map.features.filter((f) => dirsOf(f.seam).includes(m.dir)).map((f) => f.id),
      implOf: map.features
        .filter((f) => dirsOf(f.impl).includes(m.dir))
        .map((f) => ({ id: f.id, seam: f.seam })),
    };
  });
  const guards: Guard[] = guardsFor(queryWords(text));
  if (o.json) {
    console.log(
      JSON.stringify({
        query: text,
        note,
        features: features.map(
          ({ id, status, seam, family, name, contract, consumers, parallel }) => ({
            id,
            status,
            seam,
            family,
            name,
            contract,
            consumers,
            parallel,
          }),
        ),
        modules,
        guards,
        stale,
      }),
    );
    return 0;
  }
  if (note) console.log(note);
  if (features.length + modules.length === 0) console.log('no hits');
  for (const f of features) printFeature(f);
  for (const m of modules) printModule(m);
  if (guards.length > 0) {
    console.log('guards:');
    for (const g of guards) console.log(`  ${g.id}: ${g.text}`);
  }
  if (stale > 0) console.log(`feature map stale (${stale}): run bun run dup:features --check`);
  return 0;
}

function main(): number {
  const { values: o, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      limit: { type: 'string' },
      json: { type: 'boolean', default: false },
      fts: { type: 'boolean', default: false },
      semantic: { type: 'boolean', default: false },
    },
  });
  const text = positionals.join(' ').trim();
  if (text === '' || (o.limit !== undefined && !(Number(o.limit) >= 1))) {
    console.error('usage: dup:find <words...> [--limit 10] [--json] [--fts|--semantic]');
    return 2;
  }
  return findMain(text, o);
}

if (import.meta.main) process.exit(main());
