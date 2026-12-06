#!/usr/bin/env bun
/**
 * Committed capability index: format, init, check, stats.
 *   bun run dup:index --check [--warn] [--dir <index dir>] [--tree <tree>]
 *   bun run dup:index --init [--tree <tree>] [--out <dir>]
 *     [--records <inventory dir> --records-base <sha>]
 *   bun run dup:index --stats [--dir <dir>]
 *   bun run dup:index --apply-proposals [--dir <dir>]
 *   bun run dup:index --capabilities [--dir <dir>]
 * Directory `scripts/dedup/testdata/index/`: one TSV per source directory (`# dir`, `#f <file>
 * <blob12>` per in-scope file, then rows `label symbol file:line src hash description`), plus
 * `meta.json`. Format details: docs/DEV_ENVIRONMENT.md "Capability index".
 */
import type { Database } from 'bun:sqlite';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { byCodepoint, dataPath, git, ROOT, readBlobs } from './config';
import { classify } from './files';
import {
  buildFlows,
  compareFlows,
  type Flow,
  flowFileNames,
  flowProblems,
  loadGraph,
  readFlows,
  serializeFlows,
  type TrimStep,
  trimFlows,
} from './flows';
import { finalLabel, readRecordsDir } from './reduce';
import {
  type InventoryRecord,
  loadVocabulary,
  parseLabel,
  termSets,
  type Vocabulary,
} from './schema';
import { fileUnits, openIndex, type SkeletonUnit } from './skeleton';
import { bodyHash, gitBlob, keyUnits, SOURCE } from './stale';
import { splitWords } from './words';

export const SRC = ['G', 'F', 'g', 'f', 'd', 's'] as const;
export type Src = (typeof SRC)[number];
export const MAX_DESC = 120;
export const MAX_FILE_BYTES = 32 * 1024;
export const CAP_BYTES = 5_000_000;
export const SKIP_PATH = /(^|\/)(node_modules|dist|build|testdata|\.codegraph|vendor)\//;
const HEX12 = /^[0-9a-f]{12}$/;

export interface Row {
  file: string;
  symbol: string;
  line: number;
  label: string;
  src: Src;
  hash: string;
  desc: string;
}

export interface Index {
  vocab: number;
  /** Path to 12-hex blob id of every in-scope file. */
  blobs: Map<string, string>;
  rows: Row[];
  flows: Flow[];
}

export const defaultDir = (tree: string = ROOT): string => dataPath(tree, 'index');
export const isAi = (src: Src): boolean => src !== 'd' && src !== 's';
export const upper = (src: Src): Src => src.toUpperCase() as Src;
export const lower = (src: Src): Src => src.toLowerCase() as Src;

/** Text of a row for embedding: label (or symbol) words, description, directory words. */
export function embedText(r: Row): string {
  const name = splitWords(r.label === '-' ? r.symbol : r.label).join(' ');
  return [name, r.desc, splitWords(dirOf(r.file)).join(' ')].filter(Boolean).join('. ');
}

/** One-line text of at most `MAX_DESC` chars. */
export function oneLine(text: string): string {
  const t = text.replace(/\s+/g, ' ').trim();
  return t.length <= MAX_DESC ? t : t.slice(0, MAX_DESC).trimEnd();
}

export const dirOf = (file: string) =>
  file.includes('/') ? file.slice(0, file.lastIndexOf('/')) : '.';
export const baseOf = (file: string) => file.slice(file.lastIndexOf('/') + 1);
export const joinPath = (dir: string, base: string) => (dir === '.' ? base : `${dir}/${base}`);
export const slugOf = (dir: string) => (dir === '.' ? '_root' : dir.replaceAll('/', '__'));

/** Row keys `file#symbol~n`: n counts same-named rows of a file in order. */
export function rowKeys(rows: readonly Row[]): string[] {
  const seen = new Map<string, number>();
  return rows.map((r) => {
    const base = `${r.file}#${r.symbol}`;
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    return `${base}~${n}`;
  });
}

/** Dir files and their text: `<slug>.tsv`, split at 32 KB (`<slug>~2.tsv`); flows in `flows/`. */
export function serialize(index: Index): Map<string, string> {
  const byDir = new Map<string, Map<string, Row[]>>();
  for (const f of index.blobs.keys()) {
    const dir = byDir.get(dirOf(f)) ?? new Map<string, Row[]>();
    dir.set(f, []);
    byDir.set(dirOf(f), dir);
  }
  for (const r of index.rows) byDir.get(dirOf(r.file))?.get(r.file)?.push(r);
  const out = new Map<string, string>();
  for (const dir of [...byDir.keys()].sort(byCodepoint)) {
    const files = [...(byDir.get(dir) ?? [])].sort(([a], [b]) => byCodepoint(baseOf(a), baseOf(b)));
    const header = `# dir ${dir}\n`;
    const chunks: { f: string; r: string }[] = [];
    let cur = { f: '', r: '' };
    const size = () => header.length + cur.f.length + cur.r.length;
    const flush = () => {
      if (cur.f !== '') chunks.push(cur);
      cur = { f: '', r: '' };
    };
    for (const [file, rows] of files) {
      const fline = `#f ${baseOf(file)} ${index.blobs.get(file)}\n`;
      const texts = rows
        .sort((a, b) => a.line - b.line)
        .map(
          (r) =>
            `${[r.label, r.symbol, `${baseOf(r.file)}:${r.line}`, r.src, r.hash, r.desc].join('\t')}\n`,
        );
      // A file that overflows continues in the next chunk under its own repeated `#f` line.
      if (cur.f !== '' && size() + fline.length + (texts[0]?.length ?? 0) > MAX_FILE_BYTES) flush();
      cur.f += fline;
      for (const t of texts) {
        if (size() + t.length > MAX_FILE_BYTES) {
          flush();
          cur.f += fline;
        }
        cur.r += t;
      }
    }
    flush();
    chunks.forEach((c, i) => {
      out.set(`${slugOf(dir)}${i === 0 ? '' : `~${i + 1}`}.tsv`, `${header}${c.f}${c.r}`);
    });
  }
  for (const [name, text] of serializeFlows(index.flows)) out.set(`flows/${name}`, text);
  return out;
}

export const totalBytes = (files: ReadonlyMap<string, string>): number =>
  [...files.values()].reduce((n, t) => n + Buffer.byteLength(t), 0);

export function writeIndex(dir: string, index: Index): Map<string, string> {
  const files = serialize(index);
  mkdirSync(dir, { recursive: true });
  for (const name of readdirSync(dir))
    if (name.endsWith('.tsv') && name !== 'capabilities.tsv' && !files.has(name))
      rmSync(join(dir, name));
  for (const name of flowFileNames(dir))
    if (!files.has(`flows/${name}`)) rmSync(join(dir, 'flows', name));
  if (index.flows.length > 0) mkdirSync(join(dir, 'flows'), { recursive: true });
  for (const [name, text] of files) writeFileSync(join(dir, name), text);
  writeFileSync(
    join(dir, 'meta.json'),
    `${JSON.stringify({ v: 1, vocab: index.vocab }, null, 2)}\n`,
  );
  return files;
}

export const dirFileNames = (dir: string): string[] =>
  existsSync(dir)
    ? readdirSync(dir)
        .filter((n) => n.endsWith('.tsv') && n !== 'capabilities.tsv')
        .sort(byCodepoint)
    : [];

export interface Parsed {
  index: Index;
  problems: string[];
  bytes: number;
}

interface ChunkState {
  dirPath: string;
  local: Set<string>;
  prevBase: string;
  prevLine: number;
  prevF: string;
}

function parseFileLine(raw: string, at: string, st: ChunkState, index: Index, problems: string[]) {
  const [, base, blob] = raw.split(' ');
  if (!base || !HEX12.test(blob ?? '')) {
    problems.push(`${at}: bad #f line`);
    return;
  }
  if (st.prevF !== '' && byCodepoint(st.prevF, base) >= 0) problems.push(`${at}: #f not sorted`);
  st.prevF = base;
  st.local.add(base);
  index.blobs.set(joinPath(st.dirPath, base), blob);
}

function parseRowLine(raw: string, at: string, st: ChunkState, index: Index, problems: string[]) {
  const cols = raw.split('\t');
  if (cols.length !== 6) {
    problems.push(`${at}: ${cols.length} columns, want 6`);
    return;
  }
  const [label, symbol, loc, src, hash, desc] = cols;
  const colon = loc.lastIndexOf(':');
  const base = loc.slice(0, colon);
  const line = Number(loc.slice(colon + 1));
  if (colon < 0 || !Number.isInteger(line) || line < 1) problems.push(`${at}: bad location`);
  else if (!st.local.has(base)) problems.push(`${at}: file ${base} has no #f line`);
  if (!(SRC as readonly string[]).includes(src)) problems.push(`${at}: bad src ${src}`);
  if (!HEX12.test(hash)) problems.push(`${at}: bad hash`);
  if (desc.length > MAX_DESC) problems.push(`${at}: description over ${MAX_DESC} chars`);
  if (symbol === '') problems.push(`${at}: empty symbol`);
  if (byCodepoint(st.prevBase, base) > 0 || (base === st.prevBase && line < st.prevLine))
    problems.push(`${at}: rows not sorted`);
  st.prevBase = base;
  st.prevLine = line;
  index.rows.push({
    file: joinPath(st.dirPath, base),
    symbol,
    line,
    label,
    src: src as Src,
    hash,
    desc,
  });
}

function parsePart(name: string, text: string, index: Index, problems: string[]) {
  if (Buffer.byteLength(text) > MAX_FILE_BYTES && text.split('\n#f ').length > 2)
    problems.push(`${name}: over ${MAX_FILE_BYTES} bytes`);
  const lines = text.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  const head = /^# dir (.+)$/.exec(lines[0] ?? '');
  if (!head) {
    problems.push(`${name}:1: first line is not "# dir <path>"`);
    return;
  }
  const st: ChunkState = {
    dirPath: head[1],
    local: new Set(),
    prevBase: '',
    prevLine: 0,
    prevF: '',
  };
  lines.slice(1).forEach((raw, i) => {
    const at = `${name}:${i + 2}`;
    if (raw.startsWith('#f ')) parseFileLine(raw, at, st, index, problems);
    else parseRowLine(raw, at, st, index, problems);
  });
}

/** Reads the index directory; syntax and sort problems are collected, never thrown. */
export function readIndex(dir: string): Parsed {
  const index: Index = { vocab: 0, blobs: new Map(), rows: [], flows: [] };
  const problems: string[] = [];
  let bytes = 0;
  const metaPath = join(dir, 'meta.json');
  if (existsSync(metaPath)) {
    const m = JSON.parse(readFileSync(metaPath, 'utf8')) as { vocab?: number };
    index.vocab = m.vocab ?? 0;
  } else problems.push('meta.json: missing');
  for (const name of dirFileNames(dir)) {
    const text = readFileSync(join(dir, name), 'utf8');
    bytes += Buffer.byteLength(text);
    parsePart(name, text, index, problems);
  }
  const fl = readFlows(dir);
  index.flows = fl.flows;
  problems.push(...fl.problems);
  return { index, problems, bytes: bytes + fl.bytes };
}

/** Label problems of rows against the vocabulary; `-` is valid. */
export function labelProblems(
  rows: readonly Pick<Row, 'file' | 'symbol' | 'label'>[],
  v: Vocabulary,
): string[] {
  const sets = termSets(v, v.version);
  const out: string[] = [];
  for (const r of rows) {
    if (r.label === '-') continue;
    const p = parseLabel(r.label, false);
    if (!p || !sets.verbs.has(p.verb) || !sets.objects.has(p.object))
      out.push(`${r.file}#${r.symbol}: label ${r.label} not in vocabulary`);
  }
  return out;
}

/** In-scope tracked or new files of a tree: path to working-tree blob id (40 hex). */
export function scanTree(tree: string): Map<string, string> {
  const files = git(['ls-files', '-co', '--exclude-standard', '-z'], tree)
    .split('\0')
    .filter((f) => f && SOURCE.test(f) && !SKIP_PATH.test(f) && !f.endsWith('.d.ts'));
  const out = new Map<string, string>();
  for (const f of [...new Set(files)].sort(byCodepoint)) {
    const abs = join(tree, f);
    if (!existsSync(abs)) continue;
    const buf = readFileSync(abs);
    const head = buf.subarray(0, 2048).toString('utf8').split('\n', 5);
    const c = classify(f, head, new Set()).class;
    if (c === 'prod' || c === 'test') out.set(f, gitBlob(buf));
  }
  return out;
}

export interface FreshDiff {
  changed: string[];
  added: string[];
  removed: string[];
}

export function compareBlobs(index: Index, scan: ReadonlyMap<string, string>): FreshDiff {
  const out: FreshDiff = { changed: [], added: [], removed: [] };
  for (const [f, blob] of scan) {
    const old = index.blobs.get(f);
    if (old === undefined) out.added.push(f);
    else if (old !== blob.slice(0, 12)) out.changed.push(f);
  }
  for (const f of index.blobs.keys()) if (!scan.has(f)) out.removed.push(f);
  return out;
}

export interface UnitInfo {
  name: string;
  kind: string;
  line: number;
  end: number;
  hash: string;
  desc: string;
  stub: 'd' | 's';
}

const stripDoc = (doc: string): string =>
  doc
    .split('\n')
    .map((l) => l.replace(/^\s*(\/\*\*?|\*\/?|\/\/+)\s?/, '').replace(/\s*\*\/\s*$/, ''))
    .join(' ');

const firstSentence = (doc: string): string => oneLine(stripDoc(doc).split(/(?<=\.)\s/)[0]);

interface NodeInfo {
  name: string;
  start_line: number;
  signature: string | null;
  docstring: string | null;
}

/** In-scope units of a file with body hashes and stub text; Go test funcs are dropped. */
export function unitInfos(
  file: string,
  lines: readonly string[],
  db: Database,
  indexed: ReadonlySet<string>,
): UnitInfo[] {
  const units: SkeletonUnit[] = fileUnits(file, lines, db, indexed);
  const keyed = keyUnits(units, lines);
  const nodes = new Map(
    (
      db
        .query('select name, start_line, signature, docstring from nodes where file_path = ?')
        .all(file) as NodeInfo[]
    ).map((n) => [`${n.name}@${n.start_line}`, n]),
  );
  const out: UnitInfo[] = [];
  units.forEach((u, i) => {
    const n = nodes.get(`${u.name}@${u.line}`);
    const doc = n?.docstring ? firstSentence(n.docstring) : '';
    const sig = n?.signature ? oneLine(`${u.name}${n.signature}`) : '';
    const desc = oneLine([sig, doc].filter(Boolean).join('; ')) || oneLine(`${u.kind} ${u.name}`);
    out.push({
      name: u.name.replace(/\s+/g, ' '),
      kind: u.kind,
      line: u.line,
      end: u.end,
      hash: keyed[i].hash,
      desc,
      stub: doc ? 'd' : 's',
    });
  });
  return out;
}

export const stubRow = (file: string, u: UnitInfo): Row => ({
  file,
  symbol: u.name,
  line: u.line,
  label: '-',
  src: u.stub,
  hash: u.hash,
  desc: u.desc,
});

/** AI record for a unit: exact id, else the same-order record of a same-named symbol. */
export function pairRecords(
  units: readonly { id: string; file: string; name: string }[],
  records: readonly InventoryRecord[],
): Map<string, InventoryRecord> {
  const byId = new Map(records.map((r) => [r.id, r]));
  const byName = new Map<string, InventoryRecord[]>();
  for (const r of records)
    byName.set(`${r.file}#${r.name}`, [...(byName.get(`${r.file}#${r.name}`) ?? []), r]);
  const unitsByName = new Map<string, typeof units>();
  for (const u of units)
    unitsByName.set(`${u.file}#${u.name}`, [...(unitsByName.get(`${u.file}#${u.name}`) ?? []), u]);
  const out = new Map<string, InventoryRecord>();
  for (const u of units) {
    const exact = byId.get(u.id);
    if (exact) {
      out.set(u.id, exact);
      continue;
    }
    const key = `${u.file}#${u.name}`;
    const rs = byName.get(key) ?? [];
    const us = unitsByName.get(key) ?? [];
    const at = us.indexOf(u);
    if (rs.length === us.length && rs[at]) out.set(u.id, rs[at]);
  }
  return out;
}

const fileLines = (text: string): string[] => {
  const lines = text.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  return lines;
};

export const indexedFiles = (db: Database): Set<string> =>
  new Set((db.query('select path from files').all() as { path: string }[]).map((r) => r.path));

/** Lines of a working-tree file. */
export const readLines = (tree: string, file: string): string[] =>
  fileLines(readFileSync(join(tree, file), 'utf8'));

/**
 * Rows trimmed to the byte cap: first rows of at most 2 lines (`short`) with src F, d or s, then
 * test-helper rows with src s. Returns the dropped count.
 */
export function trimToCap(index: Index, short: ReadonlySet<Row>): number {
  const size = () => totalBytes(serialize(index));
  const tiers: ((r: Row) => boolean)[] = [
    (r) => short.has(r) && (r.src === 'F' || r.src === 'd' || r.src === 's'),
    (r) => r.src === 's' && classify(r.file, null, new Set()).class === 'test',
  ];
  let dropped = 0;
  for (const drop of tiers) {
    if (size() <= CAP_BYTES) break;
    const before = index.rows.length;
    index.rows = index.rows.filter((r) => !drop(r));
    dropped += before - index.rows.length;
  }
  return dropped;
}

/** Puts an inventory record's label on a stub row; false when the label is not valid. */
function carryLabel(
  row: Row,
  u: UnitInfo,
  rec: InventoryRecord,
  baseLines: readonly string[] | undefined,
  vocab: Vocabulary,
  sets: { verbs: Set<string>; objects: Set<string> },
): boolean {
  const label = finalLabel(rec, vocab);
  const p = parseLabel(label, false);
  if (!p || !sets.verbs.has(p.verb) || !sets.objects.has(p.object) || !rec.behavior) return false;
  const baseHash = baseLines ? bodyHash(baseLines, rec.line, rec.end, rec.name) : u.hash;
  const fresh = baseHash === u.hash;
  row.label = label;
  row.src = rec.generic ? (fresh ? 'G' : 'g') : fresh ? 'F' : 'f';
  row.hash = baseHash;
  row.desc = oneLine(rec.behavior);
  return true;
}

export interface InitOptions {
  tree: string;
  records?: InventoryRecord[];
  recordsBase?: string;
}

export interface InitReport {
  files: number;
  units: number;
  carried: number;
  lowered: number;
  invalid: number;
  trimmed: number;
  flows: number;
  flowTrim: TrimStep[];
}

/** Builds a full index of a tree: stub rows, plus carried labels from inventory records. */
export function buildIndex(opts: InitOptions): { index: Index; report: InitReport } {
  const db = openIndex(join(opts.tree, '.codegraph', 'codegraph.db'), { strict: true });
  const vocab = loadVocabulary();
  const sets = termSets(vocab, vocab.version);
  const indexed = indexedFiles(db);
  const scan = scanTree(opts.tree);
  const recordsByFile = new Map<string, InventoryRecord[]>();
  for (const r of opts.records ?? [])
    recordsByFile.set(r.file, [...(recordsByFile.get(r.file) ?? []), r]);
  const baseLines = new Map<string, string[]>();
  if (opts.recordsBase) {
    const blobs = readBlobs(opts.recordsBase, [...recordsByFile.keys()], opts.tree);
    for (const [f, buf] of blobs) if (buf) baseLines.set(f, fileLines(buf.toString('utf8')));
  }
  const index: Index = {
    vocab: vocab.version,
    blobs: new Map([...scan].map(([f, b]) => [f, b.slice(0, 12)])),
    rows: [],
    flows: [],
  };
  const short = new Set<Row>();
  const report: InitReport = {
    files: scan.size,
    units: 0,
    carried: 0,
    lowered: 0,
    invalid: 0,
    trimmed: 0,
    flows: 0,
    flowTrim: [],
  };
  for (const file of scan.keys()) {
    const lines = readLines(opts.tree, file);
    const infos = unitInfos(file, lines, db, indexed);
    const recs = recordsByFile.get(file) ?? [];
    const paired = pairRecords(
      infos.map((u) => ({ id: `${file}#${u.name}@${u.line}`, file, name: u.name })),
      recs,
    );
    for (const u of infos) {
      report.units += 1;
      const rec = paired.get(`${file}#${u.name}@${u.line}`);
      const row = stubRow(file, u);
      if (rec) {
        const ok = carryLabel(row, u, rec, baseLines.get(file), vocab, sets);
        if (!ok) report.invalid += 1;
        else {
          report.carried += 1;
          if (row.src === 'g' || row.src === 'f') report.lowered += 1;
        }
      }
      if (u.end - u.line + 1 <= 2) short.add(row);
      index.rows.push(row);
    }
  }
  report.trimmed = trimToCap(index, short);
  index.flows = buildFlows(index.rows, loadGraph(index.rows, db));
  report.flowTrim = trimFlows(index);
  report.flows = index.flows.length;
  return { index, report };
}

/** Flow problems of a fresh-by-blob index: rows, hashes and the flows the graph builds now. */
function flowStale(index: Index, tree: string): string[] {
  const dbPath = join(tree, '.codegraph', 'codegraph.db');
  if (!existsSync(dbPath)) return ['flows unchecked: run codegraph sync'];
  const db = openIndex(dbPath, { strict: true });
  try {
    const d = compareFlows(index.flows, buildFlows(index.rows, loadGraph(index.rows, db)));
    const n = d.missing.length + d.extra.length + d.changed.length;
    return n === 0
      ? []
      : [
          `index stale: flows ${d.missing.length} missing, ${d.extra.length} extra, ${d.changed.length} changed; run bun run dup:map:refresh`,
          ...[...d.missing, ...d.extra, ...d.changed].slice(0, 10).map((k) => `  ${k}`),
        ];
  } finally {
    db.close();
  }
}

function check(dir: string, tree: string, warn: boolean): number {
  const t0 = performance.now();
  if (dirFileNames(dir).length === 0) {
    console.log('index: none');
    return 0;
  }
  const { index, problems, bytes } = readIndex(dir);
  problems.push(...labelProblems(index.rows, loadVocabulary()));
  problems.push(
    ...flowProblems(index),
    ...labelProblems(
      index.flows
        .filter((f) => f.label !== '-')
        .map((f) => ({ file: f.entry, symbol: '', label: f.label })),
      loadVocabulary(),
    ),
  );
  if (bytes > CAP_BYTES) problems.push(`over cap ${bytes}`);
  if (problems.length > 0) {
    for (const p of problems.slice(0, 20)) console.error(`index: ${p}`);
    console.error(`index: malformed, ${problems.length} problems`);
    return 1;
  }
  const d = compareBlobs(index, scanTree(tree));
  const n = d.changed.length + d.added.length + d.removed.length;
  if (n === 0) {
    const stale = flowStale(index, tree);
    if (stale.length > 0) {
      for (const l of stale) console.log(l);
      return warn ? 0 : 1;
    }
    console.log(
      `index fresh (${index.rows.length} rows, ${index.flows.length} flows): ${index.blobs.size} files (${Math.round(performance.now() - t0)} ms)`,
    );
    return 0;
  }
  const msg = `index stale: ${d.changed.length} changed, ${d.added.length} new, ${d.removed.length} removed; run bun run dup:map:refresh`;
  console.log(msg);
  for (const f of [...d.changed, ...d.added, ...d.removed].slice(0, 10)) console.log(`  ${f}`);
  if (warn && process.env.GITHUB_ACTIONS) console.log(`::warning::${msg}`);
  return warn ? 0 : 1;
}

function stats(dir: string): number {
  const { index, problems, bytes } = readIndex(dir);
  const files = serialize(index);
  const bySrc = new Map<string, number>();
  for (const r of index.rows) bySrc.set(r.src, (bySrc.get(r.src) ?? 0) + 1);
  const largest = Math.max(0, ...[...files.values()].map((t) => Buffer.byteLength(t)));
  const flowFiles = [...files.keys()].filter((n) => n.startsWith('flows/')).length;
  console.log(
    `index: ${index.rows.length} rows, ${index.blobs.size} files, ${files.size - flowFiles} dir files`,
  );
  console.log(
    `index: ${index.flows.length} flows in ${flowFiles} flow files, ${index.flows.filter((f) => f.src === 'c').length} composed`,
  );
  console.log(
    `index: ${bytes} bytes (cap ${CAP_BYTES}), largest file ${largest} (cap ${MAX_FILE_BYTES})`,
  );
  console.log(
    `index: src ${[...bySrc]
      .sort()
      .map(([s, n]) => `${s} ${n}`)
      .join(', ')}`,
  );
  const labelled = index.rows.filter((r) => r.label !== '-').length;
  console.log(`index: labelled ${labelled}, unlabelled ${index.rows.length - labelled}`);
  const lowered = index.rows.filter((r) => r.src === 'g' || r.src === 'f').length;
  console.log(
    `index: backlog ${index.rows.length - labelled} unlabelled rows, ${lowered} lowered rows`,
  );
  for (const p of problems.slice(0, 10)) console.log(`index: problem ${p}`);
  return 0;
}

interface Proposal {
  key: string;
  label: string;
  proposed: string;
}

/** Applies `proposed.jsonl` through the record label rules; proposals still unaccepted stay. */
export function applyProposals(dir: string): number {
  const path = join(dir, 'proposed.jsonl');
  if (!existsSync(path)) {
    console.log('index: no proposed.jsonl');
    return 0;
  }
  const parsed = readIndex(dir);
  const vocab = loadVocabulary();
  const sets = termSets(vocab, vocab.version);
  const keys = rowKeys(parsed.index.rows);
  const at = new Map(keys.map((k, i) => [k, i]));
  const left: Proposal[] = [];
  let applied = 0;
  for (const text of readFileSync(path, 'utf8').split('\n').filter(Boolean)) {
    const p = JSON.parse(text) as Proposal;
    const i = at.get(p.key);
    if (i === undefined) continue;
    const label = finalLabel({ label: p.label, proposed: p.proposed } as InventoryRecord, vocab);
    const parsedLabel = parseLabel(label, false);
    const valid =
      !!parsedLabel && sets.verbs.has(parsedLabel.verb) && sets.objects.has(parsedLabel.object);
    if (valid && label !== p.label) {
      parsed.index.rows[i].label = label;
      applied += 1;
    } else left.push(p);
  }
  writeIndex(dir, parsed.index);
  if (left.length > 0) writeFileSync(path, `${left.map((p) => JSON.stringify(p)).join('\n')}\n`);
  else rmSync(path);
  console.log(`index: ${applied} proposals applied, ${left.length} left`);
  return 0;
}

/** `capabilities.tsv`: keeps agent rows (auto 0), regenerates one auto row per verb.object. */
function capabilities(dir: string): number {
  const { index } = readIndex(dir);
  const path = join(dir, 'capabilities.tsv');
  const kept = existsSync(path)
    ? readFileSync(path, 'utf8')
        .split('\n')
        .filter((l) => l && l.split('\t')[3] === '0')
    : [];
  const covered = new Set(kept.flatMap((l) => l.split('\t')[2].split(',')));
  const groups = new Map<string, Set<string>>();
  for (const r of index.rows) {
    if (r.label === '-' || covered.has(r.label)) continue;
    const vo = r.label.split('.').slice(0, 2).join('.');
    groups.set(vo, (groups.get(vo) ?? new Set()).add(r.label));
  }
  const rows = [...groups]
    .sort(([a], [b]) => byCodepoint(a, b))
    .map(([vo, labels], i) =>
      [`K-auto-${String(i + 1).padStart(4, '0')}`, vo, [...labels].sort().join(','), '1'].join(
        '\t',
      ),
    );
  writeFileSync(path, `${[...kept, ...rows].join('\n')}\n`);
  console.log(`index: capabilities ${kept.length} agent, ${rows.length} auto`);
  return 0;
}

/** SHA-1 of the index files, for caches keyed by index content. */
export function indexSha(dir: string): string {
  const h = createHash('sha1');
  const names = [
    ...dirFileNames(dir),
    ...flowFileNames(dir).map((n) => `flows/${n}`),
    ...(existsSync(join(dir, 'capabilities.tsv')) ? ['capabilities.tsv'] : []),
  ];
  for (const n of names) h.update(n).update(readFileSync(join(dir, n)));
  return h.digest('hex');
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      check: { type: 'boolean', default: false },
      warn: { type: 'boolean', default: false },
      init: { type: 'boolean', default: false },
      stats: { type: 'boolean', default: false },
      'apply-proposals': { type: 'boolean', default: false },
      capabilities: { type: 'boolean', default: false },
      dir: { type: 'string' },
      tree: { type: 'string' },
      out: { type: 'string' },
      records: { type: 'string' },
      'records-base': { type: 'string' },
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  const dir = resolve(o.dir ?? defaultDir());
  if (o.check) return check(dir, tree, o.warn ?? false);
  if (o.stats) return stats(dir);
  if (o['apply-proposals']) return applyProposals(dir);
  if (o.capabilities) return capabilities(dir);
  if (o.init) {
    if (!!o.records !== !!o['records-base']) {
      console.error('dup:index: --records and --records-base go together');
      return 2;
    }
    const records = o.records ? readRecordsDir(resolve(o.records)) : undefined;
    const { index, report } = buildIndex({ tree, records, recordsBase: o['records-base'] });
    const out = resolve(o.out ?? defaultDir(tree));
    const files = writeIndex(out, index);
    const largest = Math.max(0, ...[...files.values()].map((t) => Buffer.byteLength(t)));
    console.log(
      `index: ${index.rows.length} rows of ${report.units} units, ${report.files} files, ${files.size} dir files, ${totalBytes(files)} bytes, largest ${largest}`,
    );
    console.log(
      `index: carried ${report.carried} (${report.lowered} lowered), invalid labels ${report.invalid}, trimmed ${report.trimmed} to fit cap, ${report.flows} flows`,
    );
    for (const t of report.flowTrim) console.error(`index: flow trim ${t.dir} ${t.bytes} bytes`);
    const over = totalBytes(files) > CAP_BYTES;
    if (over) console.error('index: over cap after flow trim');
    return over || report.flowTrim.length > 0 ? 1 : 0;
  }
  console.error(
    'usage: dup:index --check [--warn] | --init | --stats | --apply-proposals | --capabilities',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
