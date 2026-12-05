#!/usr/bin/env bun
/**
 * Retrieval arms and scorers (experiment d). Reads testdata/p808/d/queries.json.
 *   bun scripts/dedup/retrieval.ts --smoke     embedding smoke test (3 strings, bun then node 22)
 *   bun scripts/dedup/retrieval.ts --run       all arms, writes d/rankings.json and d/results.json
 * Embedding arms run only when d/embed-smoke.json says ok; otherwise results say "not run: <why>".
 */
import { Database } from 'bun:sqlite';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { readJson, TOOL_DIR, writeJson } from './config';
import { buildIndex, collectRows, type Row, rowText, search } from './find';
import { BASE_TREE, p808, RUNS, writeText } from './p808common';
import { loadRecords } from './reduce';
import { queryWords } from './words';

export const ARMS = [
  'rg',
  'cg-query',
  'cg-explore',
  'fts-stub',
  'fts-map',
  'emb-stub',
  'emb-map',
  'hybrid',
] as const;
export type Arm = (typeof ARMS)[number];
export const STYLES = ['plain', 'ident'] as const;
type Style = (typeof STYLES)[number];

export interface Query {
  target: string;
  kind: 'cluster' | 'generic';
  members: { file: string; name: string }[];
  plain: string;
  ident: string;
}

/** Ranked keys of one run: files and `file#name` symbols, best first. */
export interface Ranked {
  files: string[];
  symbols: string[];
}

const TOP = 10;
const FUSE = 30;
const unique = (xs: readonly string[]) => [...new Set(xs)];
const key = (file: string, name: string) => `${file}#${name}`;

function run(cmd: string[], cwd: string): string {
  const r = spawnSync(cmd[0], cmd.slice(1), { cwd, encoding: 'utf8', maxBuffer: 1 << 28 });
  return r.stdout ?? '';
}

function rgArm(text: string): Ranked {
  const score = new Map<string, { words: number; hits: number }>();
  for (const w of queryWords(text)) {
    const out = run(
      ['rg', '-i', '-w', '-c', '--no-messages', '-g', '*.{go,ts,mts,vue,sh,sql,css}', '-e', w, '.'],
      BASE_TREE,
    );
    for (const line of out.split('\n').filter(Boolean)) {
      const at = line.lastIndexOf(':');
      const file = line.slice(0, at).replace(/^\.\//, '');
      const s = score.get(file) ?? { words: 0, hits: 0 };
      s.words += 1;
      s.hits += Number(line.slice(at + 1));
      score.set(file, s);
    }
  }
  const files = [...score]
    .sort(([a, x], [b, y]) => y.words * 10 + y.hits - (x.words * 10 + x.hits) || (a < b ? -1 : 1))
    .map(([f]) => f)
    .slice(0, TOP);
  return { files, symbols: [] };
}

function cgQueryArm(text: string): Ranked {
  const out = run(
    ['codegraph', 'query', '--json', '-l', String(TOP), '-p', BASE_TREE, text],
    BASE_TREE,
  );
  const hits = (JSON.parse(out || '[]') as { node: { filePath: string; name: string } }[]).map(
    (h) => h.node,
  );
  return {
    files: unique(hits.map((h) => h.filePath)).slice(0, TOP),
    symbols: unique(hits.map((h) => key(h.filePath, h.name))).slice(0, TOP),
  };
}

const DEFS = new Set(['function', 'method', 'component', 'class', 'constant']);

/** Files and defined symbols of `codegraph explore` output, in order of first appearance. */
export function parseExplore(out: string): Ranked {
  const files: string[] = [];
  const symbols: string[] = [];
  for (const m of out.matchAll(/^\*\*`([^`]+)`\*\* — (.*)$/gm)) {
    files.push(m[1]);
    for (const s of m[2].matchAll(/([\w$]+)\((\w+)\)/g))
      if (DEFS.has(s[2])) symbols.push(key(m[1], s[1]));
  }
  return { files: unique(files).slice(0, TOP), symbols: unique(symbols).slice(0, TOP) };
}

const cgExploreArm = (text: string): Ranked =>
  parseExplore(run(['codegraph', 'explore', '-p', BASE_TREE, text], BASE_TREE));

function ftsRank(db: Database, text: string, limit: number): Ranked {
  const hits = search(db, text, limit * 3);
  return {
    files: unique(hits.map((h) => h.file)).slice(0, limit),
    symbols: unique(hits.map((h) => key(h.file, h.name))).slice(0, limit),
  };
}

/** Reciprocal rank fusion, k = 60. */
export function fuse(lists: readonly (readonly string[])[]): string[] {
  const score = new Map<string, number>();
  for (const l of lists)
    for (const [i, k] of l.entries()) score.set(k, (score.get(k) ?? 0) + 1 / (60 + i + 1));
  return [...score].sort(([a, x], [b, y]) => y - x || (a < b ? -1 : 1)).map(([k]) => k);
}

export interface Metrics {
  n: number;
  hit1: number;
  hit3: number;
  hit10: number;
  mrr: number;
}

/** 1-based rank of the first target key within the top 10, 0 when absent. */
export const firstHit = (ranked: readonly string[], targets: ReadonlySet<string>): number => {
  const i = ranked.slice(0, TOP).findIndex((k) => targets.has(k));
  return i < 0 ? 0 : i + 1;
};

export function aggregate(ranks: readonly number[]): Metrics {
  const n = ranks.length;
  const share = (pred: (r: number) => boolean) =>
    n === 0 ? 0 : Math.round((ranks.filter(pred).length / n) * 1000) / 1000;
  const mrr = n === 0 ? 0 : ranks.reduce((a, r) => a + (r ? 1 / r : 0), 0) / n;
  return {
    n,
    hit1: share((r) => r === 1),
    hit3: share((r) => r >= 1 && r <= 3),
    hit10: share((r) => r >= 1),
    mrr: Math.round(mrr * 1000) / 1000,
  };
}

type Table = Record<string, Record<Style, { file: Metrics; symbol: Metrics | null }>>;
const EMB = new Set<string>(['emb-stub', 'emb-map', 'hybrid']);
const COST: Record<string, number> = {
  rg: 0,
  'cg-query': 0,
  'cg-explore': 0,
  'fts-stub': 1,
  'emb-stub': 1,
  'fts-map': 2,
  'emb-map': 2,
  hybrid: 2,
};

/** Search layer per the plan: floor, embedding margin, then cheapest within 0.03 of the best. */
export function pickLayer(table: Table): { layer: string; why: string } {
  const plain = (a: string) => table[a]?.plain.file;
  const arms = Object.keys(table).filter((a) => plain(a));
  const floor = arms.filter((a) => (plain(a)?.hit10 ?? 0) >= 0.7);
  if (floor.length === 0)
    return { layer: 'none', why: 'no arm reaches hit@10 0.70; keep today tools' };
  const bestPlain = Math.max(0, ...arms.filter((a) => !EMB.has(a)).map((a) => plain(a)?.mrr ?? 0));
  const qualify = floor.filter((a) => !EMB.has(a) || (plain(a)?.mrr ?? 0) - bestPlain >= 0.05);
  if (qualify.length === 0) return { layer: 'none', why: 'no qualifying arm' };
  const top = Math.max(...qualify.map((a) => plain(a)?.mrr ?? 0));
  const close = qualify.filter((a) => top - (plain(a)?.mrr ?? 0) <= 0.03);
  close.sort((a, b) => COST[a] - COST[b] || (plain(b)?.mrr ?? 0) - (plain(a)?.mrr ?? 0));
  return { layer: close[0], why: `MRR ${plain(close[0])?.mrr}, cheapest within 0.03 of ${top}` };
}

/** Map text helps when the best map arm beats the best stub arm by 0.10 on MRR and hit@10. */
export function mapHelps(table: Table): {
  delta: { mrr: number; hit10: number } | null;
  pass: boolean;
} {
  const best = (names: string[]) =>
    names
      .map((a) => table[a]?.plain.file)
      .filter((m): m is Metrics => !!m)
      .sort((a, b) => b.mrr - a.mrr)[0];
  const map = best(['fts-map', 'emb-map', 'hybrid']);
  const stub = best(['fts-stub', 'emb-stub']);
  if (!map || !stub) return { delta: null, pass: false };
  const delta = {
    mrr: Math.round((map.mrr - stub.mrr) * 1000) / 1000,
    hit10: Math.round((map.hit10 - stub.hit10) * 1000) / 1000,
  };
  return { delta, pass: delta.mrr >= 0.1 && delta.hit10 >= 0.1 };
}

const VECTOR = join(TOOL_DIR, 'vector');
const SMOKE = p808('d', 'embed-smoke.json');

function embedWith(runtime: string, texts: string[]): number[][] {
  const input = join(RUNS, 'd-embed-in.json');
  const output = join(RUNS, 'd-embed-out.json');
  writeText(input, JSON.stringify(texts));
  const r = spawnSync(runtime, ['embed.mjs', input, output], {
    cwd: VECTOR,
    encoding: 'utf8',
    maxBuffer: 1 << 28,
  });
  if (r.status !== 0)
    throw new Error(`${runtime} embed.mjs exited ${r.status}: ${r.stderr.slice(-300)}`);
  return JSON.parse(readFileSync(output, 'utf8')).vectors;
}

function smoke(): number {
  const texts = ['read rows from a table', 'close an idle connection', 'parse a JSON payload'];
  const errors: string[] = [];
  for (const runtime of ['bun', '/opt/node22/bin/node']) {
    try {
      const v = embedWith(runtime, texts);
      if (v.length === 3 && v[0].length === 384) {
        writeJson(SMOKE, { ok: true, runtime, dim: v[0].length });
        console.log(`retrieval: embedding smoke ok under ${runtime}`);
        return 0;
      }
      errors.push(`${runtime}: unexpected shape`);
    } catch (e) {
      errors.push(String((e as Error).message));
    }
  }
  writeJson(SMOKE, { ok: false, error: errors.join(' | ') });
  console.log(`retrieval: embedding smoke failed: ${errors.join(' | ')}`);
  return 0;
}

const dot = (a: readonly number[], b: readonly number[]) => a.reduce((s, x, i) => s + x * b[i], 0);

function embedRank(rows: readonly Row[], vecs: number[][], q: number[], limit: number): Ranked {
  const top = vecs
    .map((v, i) => ({ i, s: dot(v, q) }))
    .sort((a, b) => b.s - a.s)
    .slice(0, limit * 3)
    .map((x) => rows[x.i]);
  return {
    files: unique(top.map((r) => r.file)).slice(0, limit),
    symbols: unique(top.map((r) => key(r.file, r.name))).slice(0, limit),
  };
}

type Rankings = Record<string, Record<Style, Record<string, Ranked>>>;

function runArms(queries: readonly Query[]): {
  rankings: Rankings;
  notRun: Record<string, string>;
} {
  const rankings: Rankings = {};
  const notRun: Record<string, string> = {};
  const texts = (q: Query): Record<Style, string> => ({ plain: q.plain, ident: q.ident });
  const each = (arm: string, fn: (text: string) => Ranked) => {
    rankings[arm] = { plain: {}, ident: {} };
    for (const q of queries) for (const s of STYLES) rankings[arm][s][q.target] = fn(texts(q)[s]);
    console.log(`retrieval: ${arm} done`);
  };
  each('rg', rgArm);
  each('cg-query', cgQueryArm);
  each('cg-explore', cgExploreArm);
  const ixDirs = { stub: join(RUNS, 'd-index', 'stub'), map: join(RUNS, 'd-index', 'map') };
  for (const layer of ['stub', 'map'] as const) buildIndex(BASE_TREE, ixDirs[layer], layer);
  const dbs = {
    stub: new Database(join(ixDirs.stub, 'index.sqlite'), { readonly: true }),
    map: new Database(join(ixDirs.map, 'index.sqlite'), { readonly: true }),
  };
  each('fts-stub', (t) => ftsRank(dbs.stub, t, TOP));
  each('fts-map', (t) => ftsRank(dbs.map, t, TOP));
  const sm = existsSync(SMOKE)
    ? readJson<{ ok: boolean; runtime?: string; error?: string }>(SMOKE)
    : null;
  if (!sm?.ok) {
    for (const a of ['emb-stub', 'emb-map', 'hybrid'])
      notRun[a] = `not run: ${sm?.error ?? 'smoke test not run'}`;
    return { rankings, notRun };
  }
  const baseDb = new Database(join(BASE_TREE, '.codegraph', 'codegraph.db'), { readonly: true });
  const sets = {
    stub: collectRows(BASE_TREE, baseDb, []),
    map: collectRows(BASE_TREE, baseDb, loadRecords()),
  };
  const allText = unique([
    ...sets.stub.map(rowText),
    ...sets.map.map(rowText),
    ...queries.flatMap((q) => [q.plain, q.ident]),
  ]);
  const vec = embedWith(sm.runtime ?? 'bun', allText);
  const at = new Map(allText.map((t, i) => [t, i]));
  const embOf = (t: string) => vec[at.get(t) as number];
  const rowVecs = {
    stub: sets.stub.map((r) => embOf(rowText(r))),
    map: sets.map.map((r) => embOf(rowText(r))),
  };
  each('emb-stub', (t) => embedRank(sets.stub, rowVecs.stub, embOf(t), TOP));
  each('emb-map', (t) => embedRank(sets.map, rowVecs.map, embOf(t), TOP));
  rankings.hybrid = { plain: {}, ident: {} };
  for (const q of queries)
    for (const s of STYLES) {
      const t = texts(q)[s];
      const f = ftsRank(dbs.map, t, FUSE);
      const e = embedRank(sets.map, rowVecs.map, embOf(t), FUSE);
      rankings.hybrid[s][q.target] = {
        files: fuse([f.files, e.files]).slice(0, TOP),
        symbols: fuse([f.symbols, e.symbols]).slice(0, TOP),
      };
    }
  return { rankings, notRun };
}

export function scoreAll(queries: readonly Query[], rankings: Rankings): Table {
  const table: Table = {};
  for (const [arm, byStyle] of Object.entries(rankings)) {
    table[arm] = {} as Table[string];
    for (const s of STYLES) {
      const fileRanks = queries.map((q) =>
        firstHit(byStyle[s][q.target].files, new Set(q.members.map((m) => m.file))),
      );
      const hasSymbols = queries.some((q) => byStyle[s][q.target].symbols.length > 0);
      const symRanks = queries.map((q) =>
        firstHit(byStyle[s][q.target].symbols, new Set(q.members.map((m) => key(m.file, m.name)))),
      );
      table[arm][s] = {
        file: aggregate(fileRanks),
        symbol: hasSymbols ? aggregate(symRanks) : null,
      };
    }
  }
  return table;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      smoke: { type: 'boolean', default: false },
      run: { type: 'boolean', default: false },
    },
  });
  if (o.smoke) return smoke();
  if (!o.run) {
    console.error('usage: retrieval.ts --smoke | --run');
    return 2;
  }
  const queries = readJson<{ queries: Query[] }>(p808('d', 'queries.json')).queries;
  const { rankings, notRun } = runArms(queries);
  const table = scoreAll(queries, rankings);
  const help = mapHelps(table);
  const pick = pickLayer(table);
  writeJson(p808('d', 'rankings.json'), rankings);
  writeJson(p808('d', 'results.json'), {
    queries: queries.length,
    perStyle: Object.fromEntries(STYLES.map((s) => [s, queries.length])),
    table,
    notRun,
    mapHelps: { ...help, thresholds: { mrr: 0.1, hit10: 0.1 } },
    layer: pick,
  });
  console.log(
    `retrieval: map helps ${help.pass ? 'PASS' : 'FAIL'}, layer ${pick.layer} (${pick.why})`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
