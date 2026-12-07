#!/usr/bin/env bun
/**
 * Feature map: committed modules and features that `dup:find` searches, kept fresh by a
 * deterministic check (no AI). Data lives in `scripts/dedup/testdata/featmap/`:
 *   modules.tsv   generated: <dir> <lang> <doc12> <resp>, one row per Go package or frontend module
 *   features.tsv  hand-edited: <id> <status> <seam> <family> <impl> <name> <contract>
 *   bun run dup:features --check            prints `features fresh` or one line per problem, exit 1
 *   bun run dup:features --refresh          rewrites modules.tsv and moved paths in features.tsv
 *   bun run dup:features --init             builds modules.tsv from HEAD; refuses when it exists
 *   bun run dup:features --set <dir> --resp <text>   responsibility of a module without a doc
 *   bun run dup:features --stats            rows by lang and resp kind, features by status
 * The doc hash covers the module doc's first sentence only: function edits, new exports and body
 * changes never stale the map.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { byCodepoint, dataPath, ROOT } from './config';
import { FAMILIES } from './families';
import { type LiveModule, listModules, ownsFamily, treeSource } from './featscan';
import { splitWords } from './words';

export const MAP_DIR = dataPath(ROOT, 'featmap');
const MODULES_HEAD = '# featmap modules v1';
const FEATURES_HEAD = '# featmap features v1';
const MAX_RESP = 160;
const MAX_FIELD = 400;
const MAX_DIRS = 1500;
const KEBAB = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const FAMILY_IDS = new Set(FAMILIES.map((f) => f.id));

export interface ModRow {
  dir: string;
  lang: 'go' | 'ts';
  doc12: string;
  resp: string;
}

export interface FeatRow {
  id: string;
  status: string;
  seam: string;
  family: string;
  impl: string;
  name: string;
  contract: string;
}

export interface MapData {
  modules: ModRow[];
  features: FeatRow[];
}

export interface Compared {
  /** Problems of the stored map against the live tree. */
  problems: string[];
  /** The map after a refresh. */
  next: MapData;
  moves: { from: string; to: string }[];
  /** Refresh lines: moves, adds, removes and doc changes with the feature ids naming each. */
  changes: string[];
  /** Problems still left after the refresh (hand edits). */
  left: string[];
}

export const docHash = (doc: string): string =>
  doc === '' ? '-' : createHash('sha1').update(doc).digest('hex').slice(0, 12);

const dirsOf = (field: string): string[] => (field === '-' ? [] : field.split('|'));
const isLib = (d: string): boolean => d.startsWith('lib:');

function moduleProblems(modules: readonly ModRow[], live: readonly LiveModule[]): string[] {
  const out: string[] = [];
  const rows = new Map(modules.map((r) => [r.dir, r]));
  const liveBy = new Map(live.map((m) => [m.dir, m]));
  for (const m of live) {
    const r = rows.get(m.dir);
    if (!r) {
      out.push(`C2 module added: ${m.dir}`);
      continue;
    }
    if (r.lang !== m.lang) out.push(`C4 lang differs: ${m.dir} (${r.lang} in map, ${m.lang} live)`);
    if (r.doc12 !== docHash(m.doc)) out.push(`C5 doc first sentence changed: ${m.dir}`);
    if (r.resp === '!') out.push(`C6 module without doc or responsibility: ${m.dir}`);
    else if (m.doc !== '' && r.resp !== '-')
      out.push(`C6 module has a doc, resp must be '-': ${m.dir}`);
    else if (m.doc === '' && r.resp === '-')
      out.push(`C6 module lost its doc, set --resp: ${m.dir}`);
  }
  for (const r of modules) if (!liveBy.has(r.dir)) out.push(`C3 module removed or moved: ${r.dir}`);
  return out;
}

const REQUIRED: Record<string, readonly ('seam' | 'family' | 'impl')[]> = {
  guarded: ['seam', 'family'],
  seam: ['seam'],
  open: ['impl'],
  unreviewed: ['impl'],
  distinct: ['impl'],
};

function featureProblems(
  modules: readonly ModRow[],
  features: readonly FeatRow[],
  owners: ReadonlySet<string>,
): string[] {
  const out: string[] = [];
  const rows = new Set(modules.map((r) => r.dir));
  for (const f of features) {
    const at = `feature ${f.id}`;
    const need = REQUIRED[f.status];
    if (!need) out.push(`C7 ${at}: unknown status ${f.status}`);
    for (const col of need ?? [])
      if (f[col] === '-') out.push(`C7 ${at}: ${f.status} needs ${col}`);
    for (const col of ['seam', 'impl'] as const)
      for (const d of dirsOf(f[col]))
        if (!isLib(d) && !rows.has(d)) out.push(`C7 ${at}: ${col} dir not a module row: ${d}`);
    if (f.family !== '-' && !FAMILY_IDS.has(f.family))
      out.push(`C7 ${at}: unknown family ${f.family}`);
    const seam = new Set(dirsOf(f.seam));
    for (const d of dirsOf(f.impl)) if (seam.has(d)) out.push(`C7 ${at}: ${d} in seam and impl`);
  }
  const named = new Set(features.map((f) => f.family));
  for (const id of [...owners].sort(byCodepoint))
    if (!named.has(id)) out.push(`C8 family ${id} has a live owner module and no feature row`);
  return out;
}

const allProblems = (
  modules: readonly ModRow[],
  live: readonly LiveModule[],
  features: readonly FeatRow[],
  owners: ReadonlySet<string>,
): string[] => [...moduleProblems(modules, live), ...featureProblems(modules, features, owners)];

/** Normal resp for a module: `-` with a doc; without one, author text or `?` stay, else `!`. */
function respFor(doc: string, old: string): string {
  if (doc !== '') return '-';
  return old === '-' ? '!' : old;
}

export function compare(
  stored: readonly ModRow[],
  live: readonly LiveModule[],
  features: readonly FeatRow[],
  owners: ReadonlySet<string>,
): Compared {
  const problems = allProblems(stored, live, features, owners);
  const liveBy = new Map(live.map((m) => [m.dir, m]));
  const have = new Set(stored.map((r) => r.dir));
  const removed = stored.filter((r) => !liveBy.has(r.dir));
  const added = live.filter((m) => !have.has(m.dir));
  const key = (lang: string, h: string) => `${lang} ${h}`;
  const count = (xs: string[]) => {
    const c = new Map<string, number>();
    for (const x of xs) c.set(x, (c.get(x) ?? 0) + 1);
    return c;
  };
  const rc = count(removed.map((r) => key(r.lang, r.doc12)));
  const ac = count(added.map((m) => key(m.lang, docHash(m.doc))));
  const moves: { from: string; to: string }[] = [];
  const movedTo = new Map<string, ModRow>();
  for (const r of removed) {
    const k = key(r.lang, r.doc12);
    if (r.doc12 === '-' || rc.get(k) !== 1 || ac.get(k) !== 1) continue;
    const to = added.find((m) => key(m.lang, docHash(m.doc)) === k);
    if (!to) continue;
    moves.push({ from: r.dir, to: to.dir });
    movedTo.set(to.dir, r);
  }
  const rename = new Map(moves.map((m) => [m.from, m.to]));
  const namedBy = (dir: string) =>
    features
      .filter((f) => dirsOf(f.seam).includes(dir) || dirsOf(f.impl).includes(dir))
      .map((f) => f.id);
  const withIds = (dir: string) => {
    const ids = namedBy(dir);
    return ids.length > 0 ? ` (features: ${ids.join(', ')})` : '';
  };
  const changes: string[] = [];
  for (const m of moves) changes.push(`move ${m.from} to ${m.to}${withIds(m.from)}`);
  const modules: ModRow[] = [];
  const byOld = new Map(stored.map((r) => [r.dir, r]));
  for (const m of live) {
    const old = movedTo.get(m.dir) ?? byOld.get(m.dir);
    const doc12 = docHash(m.doc);
    if (!old) {
      modules.push({ dir: m.dir, lang: m.lang, doc12, resp: respFor(m.doc, '-') });
      changes.push(`add ${m.dir}`);
      continue;
    }
    if (!movedTo.has(m.dir) && old.doc12 !== doc12) changes.push(`doc ${m.dir}${withIds(m.dir)}`);
    modules.push({ dir: m.dir, lang: m.lang, doc12, resp: respFor(m.doc, old.resp) });
  }
  for (const r of removed) if (!rename.has(r.dir)) changes.push(`remove ${r.dir}${withIds(r.dir)}`);
  const mv = (field: string) =>
    field === '-'
      ? field
      : dirsOf(field)
          .map((d) => rename.get(d) ?? d)
          .join('|');
  const next: MapData = {
    modules: modules.sort((a, b) => byCodepoint(a.dir, b.dir)),
    features: features.map((f) => ({ ...f, seam: mv(f.seam), impl: mv(f.impl) })),
  };
  return {
    problems,
    next,
    moves,
    changes,
    left: allProblems(next.modules, live, next.features, owners),
  };
}

export function ownersOf(live: readonly LiveModule[]): Set<string> {
  return new Set(
    FAMILIES.filter((f) => live.some((m) => ownsFamily(m.dir, m.lang, f))).map((f) => f.id),
  );
}

// Files.

const cell = (v: string) => v.length > 0 && !/[\t\n\r]/.test(v);

function parseTable(
  path: string,
  head: string,
  cols: number,
  label: string,
): { rows: string[][]; problems: string[] } {
  const problems: string[] = [];
  if (!existsSync(path)) return { rows: [], problems: [`C1 ${label}: file missing`] };
  const lines = readFileSync(path, 'utf8').split('\n');
  if (lines.at(-1) === '') lines.pop();
  if (lines[0] !== head) problems.push(`C1 ${label}: header must be '${head}'`);
  const rows: string[][] = [];
  let prev = '';
  for (const [i, line] of lines.slice(1).entries()) {
    const at = `${label}:${i + 2}`;
    const f = line.split('\t');
    if (f.length !== cols) {
      problems.push(`C1 ${at}: ${f.length} columns, want ${cols}`);
      continue;
    }
    if (
      !f.every(
        (v, k) =>
          cell(v) && v.length <= (cols === 7 && (k === 2 || k === 4) ? MAX_DIRS : MAX_FIELD),
      )
    )
      problems.push(`C1 ${at}: empty or oversized field`);
    if (prev !== '' && byCodepoint(prev, f[0]) >= 0)
      problems.push(`C1 ${at}: rows must be sorted and unique by first column`);
    prev = f[0];
    rows.push(f);
  }
  return { rows, problems };
}

export function readMap(dir: string = MAP_DIR): MapData & { problems: string[] } {
  const m = parseTable(join(dir, 'modules.tsv'), MODULES_HEAD, 4, 'modules.tsv');
  const f = parseTable(join(dir, 'features.tsv'), FEATURES_HEAD, 7, 'features.tsv');
  const problems = [...m.problems, ...f.problems];
  const modules = m.rows.map(([d, lang, doc12, resp]) => {
    if (lang !== 'go' && lang !== 'ts') problems.push(`C1 modules.tsv: ${d}: lang ${lang}`);
    if (!/^(?:-|[0-9a-f]{12})$/.test(doc12)) problems.push(`C1 modules.tsv: ${d}: doc12 ${doc12}`);
    if (resp.length > MAX_RESP) problems.push(`C1 modules.tsv: ${d}: resp over ${MAX_RESP} chars`);
    return { dir: d, lang: lang as 'go' | 'ts', doc12, resp };
  });
  const features = f.rows.map(([id, status, seam, family, impl, name, contract]) => {
    if (!KEBAB.test(id)) problems.push(`C1 features.tsv: ${id}: id must be kebab`);
    return { id, status, seam, family, impl, name, contract };
  });
  return { modules, features, problems };
}

function writeTable(path: string, head: string, rows: string[][]): void {
  mkdirSync(join(path, '..'), { recursive: true });
  writeFileSync(path, `${[head, ...rows.map((r) => r.join('\t'))].join('\n')}\n`);
}

export function writeModules(rows: readonly ModRow[], dir: string = MAP_DIR): void {
  writeTable(
    join(dir, 'modules.tsv'),
    MODULES_HEAD,
    [...rows]
      .sort((a, b) => byCodepoint(a.dir, b.dir))
      .map((r) => [r.dir, r.lang, r.doc12, r.resp]),
  );
}

export function writeFeatures(rows: readonly FeatRow[], dir: string = MAP_DIR): void {
  writeTable(
    join(dir, 'features.tsv'),
    FEATURES_HEAD,
    [...rows]
      .sort((a, b) => byCodepoint(a.id, b.id))
      .map((r) => [r.id, r.status, r.seam, r.family, r.impl, r.name, r.contract]),
  );
}

// Search pool.

export interface PoolRow {
  kind: 'feature' | 'module';
  /** Feature id or module dir. */
  key: string;
  head: string;
  body: string;
  path: string;
  /** Text embedded for the semantic arm. */
  text: string;
}

const EXPORTS = 30;

/** One row per feature and per module; module text reads the live doc and exports. */
export function poolTexts(
  map: MapData,
  live: ReadonlyMap<string, { doc: string; exports: readonly string[] }>,
): PoolRow[] {
  const rows: PoolRow[] = [];
  const row = (kind: PoolRow['kind'], key: string, head: string, body: string, path: string) =>
    rows.push({ kind, key, head, body, path, text: [head, body, path].filter(Boolean).join('\n') });
  for (const f of map.features)
    row(
      'feature',
      f.id,
      `${f.name} ${splitWords(f.id).join(' ')}`,
      f.contract,
      dirsOf(f.seam)
        .map((d) => splitWords(d).join(' '))
        .join(' '),
    );
  for (const m of map.modules) {
    const l = live.get(m.dir);
    const doc = l?.doc || (m.resp.length > 1 ? m.resp : '');
    row(
      'module',
      m.dir,
      doc,
      (l?.exports ?? []).slice(0, EXPORTS).join(' '),
      splitWords(m.dir).join(' '),
    );
  }
  return rows;
}

// Commands.

const HINT_REFRESH = 'run bun run dup:features --refresh';
const HINT_DOC = 'add a module doc comment, or run bun run dup:features --set <dir> --resp <text>';
const HINT_EDIT = 'edit scripts/dedup/testdata/featmap/features.tsv by hand';

function report(problems: readonly string[]): number {
  if (problems.length === 0) {
    console.log('features fresh');
    return 0;
  }
  for (const p of problems) console.log(p);
  const hand = problems.some((p) => /^C[78]/.test(p));
  const gen = problems.some((p) => /^C[2-5]/.test(p));
  const doc = problems.some((p) => p.startsWith('C6'));
  if (gen) console.log(HINT_REFRESH);
  if (doc) console.log(HINT_DOC);
  if (hand) console.log(HINT_EDIT);
  return 1;
}

function current() {
  const live = listModules(treeSource(ROOT));
  return { live, owners: ownersOf(live) };
}

export function checkMap(): { code: number; problems: string[] } {
  const map = readMap();
  if (map.problems.length > 0) return { code: 1, problems: map.problems };
  const { live, owners } = current();
  const problems = compare(map.modules, live, map.features, owners).problems;
  return { code: problems.length > 0 ? 1 : 0, problems };
}

function check(): number {
  const { problems } = checkMap();
  if (problems.length > 0 && problems.every((p) => p.startsWith('C1'))) {
    for (const p of problems) console.log(p);
    console.log(HINT_EDIT);
    return 1;
  }
  return report(problems);
}

function refresh(): number {
  const map = readMap();
  if (map.problems.length > 0) return report(map.problems);
  const { live, owners } = current();
  const c = compare(map.modules, live, map.features, owners);
  writeModules(c.next.modules);
  if (c.moves.length > 0) writeFeatures(c.next.features);
  for (const line of c.changes) console.log(line);
  return report(c.left);
}

function init(): number {
  if (existsSync(join(MAP_DIR, 'modules.tsv'))) {
    console.error('init: modules.tsv exists; use --refresh');
    return 1;
  }
  const live = listModules(treeSource(ROOT));
  writeModules(
    live.map((m) => ({
      dir: m.dir,
      lang: m.lang,
      doc12: docHash(m.doc),
      resp: m.doc === '' ? '?' : '-',
    })),
  );
  console.log(`init: ${live.length} modules`);
  return 0;
}

function setResp(dir: string, resp: string): number {
  const map = readMap();
  const row = map.modules.find((r) => r.dir === dir);
  const doc = listModules(treeSource(ROOT)).find((m) => m.dir === dir)?.doc;
  if (!row) {
    console.error(`set: ${dir} is not a module row; ${HINT_REFRESH}`);
    return 2;
  }
  if (doc) {
    console.error(`set: ${dir} has a doc; its resp is '-'`);
    return 2;
  }
  if (resp.length === 0 || resp.length > MAX_RESP || !cell(resp) || ['-', '!'].includes(resp)) {
    console.error(`set: resp is 1 to ${MAX_RESP} chars on one line, not '-' or '!'`);
    return 2;
  }
  row.resp = resp;
  writeModules(map.modules);
  return report(checkMap().problems);
}

function stats(): number {
  const map = readMap();
  const kind = (r: ModRow) =>
    r.resp === '-' ? 'doc' : r.resp === '?' ? '?' : r.resp === '!' ? '!' : 'author';
  const tally = (xs: string[]) => {
    const c = new Map<string, number>();
    for (const x of xs) c.set(x, (c.get(x) ?? 0) + 1);
    return [...c]
      .sort(([a], [b]) => byCodepoint(a, b))
      .map(([k, n]) => `${k} ${n}`)
      .join(', ');
  };
  console.log(`modules ${map.modules.length}`);
  console.log(`by lang: ${tally(map.modules.map((r) => r.lang))}`);
  console.log(`by resp: ${tally(map.modules.map(kind))}`);
  console.log(`features ${map.features.length}: ${tally(map.features.map((f) => f.status))}`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      check: { type: 'boolean', default: false },
      refresh: { type: 'boolean', default: false },
      init: { type: 'boolean', default: false },
      stats: { type: 'boolean', default: false },
      set: { type: 'string' },
      resp: { type: 'string' },
    },
  });
  if (o.set !== undefined) {
    if (o.resp === undefined) {
      console.error('usage: dup:features --set <dir> --resp <text>');
      return 2;
    }
    return setResp(o.set, o.resp);
  }
  if (o.init) return init();
  if (o.refresh) return refresh();
  if (o.stats) return stats();
  if (o.check) return check();
  console.error(
    'usage: dup:features --check | --refresh | --init | --stats | --set <dir> --resp <text>',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
