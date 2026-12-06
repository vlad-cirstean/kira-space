#!/usr/bin/env bun
/**
 * Deterministic refresh of the capability index, no AI.
 *   bun run dup:map:refresh [--tree <tree>] [--dir <index dir>]
 *   bun run dup:map:refresh --set '<path>#<name>[~n]' --label <l> --desc '<text>'
 *     (--generic|--feature) [--flow]
 * Moved files keep their rows; changed files match old rows to the new units by name and body hash;
 * a unit with no old row gets a stub row. Flows are rebuilt from the CodeGraph edges and keep the
 * labels of their entry. Prints the queue of rows an author or agent should label.
 */
import type { Database } from 'bun:sqlite';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  CAP_BYTES,
  compareBlobs,
  defaultDir,
  type Index,
  indexedFiles,
  isAi,
  lower,
  MAX_DESC,
  oneLine,
  type Row,
  readIndex,
  readLines,
  rowKeys,
  scanTree,
  serialize,
  stubRow,
  totalBytes,
  type UnitInfo,
  unitInfos,
  upper,
  writeIndex,
} from './capindex';
import { INDEXED_LANGS, langOf, ROOT } from './config';
import { buildFlows, carryFlows, flowHash, loadGraph, trimFlows } from './flows';
import { loadVocabulary, parseLabel, termSets } from './schema';
import { openIndex } from './skeleton';
import { pairMoves, runCg } from './stale';

/** Current state of one in-scope file: blob id and, when it changed or is new, its units. */
export interface FileNow {
  blob: string;
  units: UnitInfo[] | null;
}

export interface QueueItem {
  why: 'new' | 'lowered';
  /** `file#name~n` of the row in the written index. */
  key: string;
  row: Row;
}

export interface Report {
  movedFiles: number;
  kept: number;
  lowered: number;
  stubsAdded: number;
  dropped: number;
}

const bySymbol = <T>(items: readonly T[], name: (t: T) => string): Map<string, number[]> => {
  const out = new Map<string, number[]>();
  items.forEach((t, i) => {
    out.set(name(t), [...(out.get(name(t)) ?? []), i]);
  });
  return out;
};

/** Old row index to unit index: same name and hash, occurrence order, rename in file. */
export function matchInFile(
  oldRows: readonly Row[],
  units: readonly UnitInfo[],
): Map<number, number> {
  const pairs = new Map<number, number>();
  const usedU = new Set<number>();
  const free = (i: number) => !pairs.has(i);
  // a: same name, body hash unchanged since the row was written.
  oldRows.forEach((r, i) => {
    const u = units.findIndex((x, j) => !usedU.has(j) && x.name === r.symbol && x.hash === r.hash);
    if (u >= 0) {
      pairs.set(i, u);
      usedU.add(u);
    }
  });
  // b: remaining same-named units by occurrence order.
  const oldBy = bySymbol(oldRows, (r) => r.symbol);
  const unitBy = bySymbol(units, (u) => u.name);
  for (const [name, olds] of oldBy) {
    const restO = olds.filter(free);
    const restU = (unitBy.get(name) ?? []).filter((j) => !usedU.has(j));
    restO.forEach((o, k) => {
      if (restU[k] === undefined) return;
      pairs.set(o, restU[k]);
      usedU.add(restU[k]);
    });
  }
  // c: rename inside the file, equal body hash.
  oldRows.forEach((r, i) => {
    if (!free(i)) return;
    const u = units.findIndex((x, j) => !usedU.has(j) && x.hash === r.hash);
    if (u >= 0) {
      pairs.set(i, u);
      usedU.add(u);
    }
  });
  return pairs;
}

/** Row of a matched unit: AI rows keep label and description, stub rows regenerate. */
function carried(old: Row, file: string, u: UnitInfo): Row {
  if (!isAi(old.src)) return stubRow(file, u);
  const src = u.hash === old.hash ? upper(old.src) : lower(old.src);
  return { ...old, file, symbol: u.name, line: u.line, src };
}

export function refreshIndex(
  old: Index,
  now: ReadonlyMap<string, FileNow>,
): {
  index: Index;
  report: Report;
  queue: QueueItem[];
  /** Key of every carried old row to its key in the new index. */
  keyMap: Map<string, string>;
} {
  const report: Report = { movedFiles: 0, kept: 0, lowered: 0, stubsAdded: 0, dropped: 0 };
  const oldBlobs = new Map(old.blobs);
  const nowBlobs = new Map([...now].map(([f, n]) => [f, n.blob.slice(0, 12)]));
  const moves = pairMoves(oldBlobs, nowBlobs);
  report.movedFiles = moves.size;
  const into = new Map<Row, Row>();
  const oldRows = new Map<string, Row[]>();
  for (const r of old.rows) oldRows.set(r.file, [...(oldRows.get(r.file) ?? []), r]);
  const out = new Map<string, Row[]>();
  const vanished: Row[] = [];
  const fresh: { file: string; u: UnitInfo; at: number }[] = [];
  const work: string[] = [];
  for (const file of now.keys()) {
    const from = [...moves].find(([, to]) => to === file)?.[0];
    const prev = oldRows.get(from ?? file) ?? [];
    if (from !== undefined || oldBlobs.get(file) === nowBlobs.get(file)) {
      out.set(
        file,
        prev.map((r) => {
          const row = { ...r, file };
          into.set(r, row);
          return row;
        }),
      );
      report.kept += prev.length;
    } else work.push(file);
  }
  for (const [file, rows] of oldRows)
    if (!now.has(file) && !moves.has(file)) vanished.push(...rows.filter((r) => isAi(r.src)));
  const queued: { why: QueueItem['why']; row: Row }[] = [];
  const unmatched = new Map<string, Row[]>();
  for (const file of work) {
    const units = now.get(file)?.units;
    if (!units) throw new Error(`refresh: no units for changed file ${file}`);
    const prev = oldRows.get(file) ?? [];
    const pairs = matchInFile(prev, units);
    const rows: Row[] = new Array(units.length);
    const matchedUnits = new Set<number>();
    prev.forEach((r, i) => {
      const u = pairs.get(i);
      if (u === undefined) {
        if (isAi(r.src)) vanished.push(r);
        else report.dropped += 1;
        return;
      }
      const row = carried(r, file, units[u]);
      into.set(r, row);
      rows[u] = row;
      matchedUnits.add(u);
      report.kept += 1;
      if (isAi(r.src) && row.src !== r.src && row.src === lower(r.src)) {
        report.lowered += 1;
        queued.push({ why: 'lowered', row });
      }
    });
    units.forEach((u, i) => {
      if (!matchedUnits.has(i)) fresh.push({ file, u, at: i });
    });
    unmatched.set(file, rows);
  }
  // d: a vanished AI row follows its body to a new unit, even into another file.
  const byHash = new Map<string, number[]>();
  fresh.forEach((f, i) => {
    byHash.set(f.u.hash, [...(byHash.get(f.u.hash) ?? []), i]);
  });
  const taken = new Set<number>();
  for (const r of vanished) {
    const i = (byHash.get(r.hash) ?? []).find((j) => !taken.has(j));
    if (i === undefined) {
      report.dropped += 1;
      continue;
    }
    taken.add(i);
    const f = fresh[i];
    const row = carried(r, f.file, f.u);
    into.set(r, row);
    (unmatched.get(f.file) as Row[])[f.at] = row;
    report.kept += 1;
  }
  fresh.forEach((f, i) => {
    if (taken.has(i)) return;
    const row = stubRow(f.file, f.u);
    (unmatched.get(f.file) as Row[])[f.at] = row;
    report.stubsAdded += 1;
    queued.push({ why: 'new', row });
  });
  for (const [file, rows] of unmatched) out.set(file, rows);
  const all = [...out.keys()].sort().flatMap((f) => out.get(f) as Row[]);
  const next: Index = {
    vocab: old.vocab,
    blobs: nowBlobs,
    rows: all,
    flows: [],
  };
  const keyOf = new Map(rowKeys(all).map((k, i) => [all[i], k]));
  const queue = queued.map((q) => ({ ...q, key: keyOf.get(q.row) as string }));
  const keyMap = new Map<string, string>();
  rowKeys(old.rows).forEach((k, i) => {
    const row = into.get(old.rows[i]);
    if (row) keyMap.set(k, keyOf.get(row) as string);
  });
  return { index: next, report, queue, keyMap };
}

function setCommand(q: QueueItem): string {
  const generic = q.row.src === 'g' ? '--generic' : '--feature';
  const label = q.row.label === '-' ? '<verb.object>' : q.row.label;
  return `bun run dup:map:refresh --set '${q.key.replace(/~1$/, '')}' --label ${label} --desc '<desc>' ${generic}`;
}

function unitsOf(db: Database, tree: string, files: readonly string[]): Map<string, UnitInfo[]> {
  const indexed = indexedFiles(db);
  const missing = files.filter(
    (f) => INDEXED_LANGS.has(langOf(f)) && !indexed.has(f) && !/(^|\/)build\//.test(f),
  );
  if (missing.length > 0)
    throw new Error(
      `CodeGraph index lacks changed files (watcher lag?):\n  ${missing.join('\n  ')}`,
    );
  const out = new Map<string, UnitInfo[]>();
  for (const f of files) out.set(f, unitInfos(f, readLines(tree, f), db, indexed));
  return out;
}

/** CodeGraph db of the tree after a sync. */
function syncedDb(tree: string): Database {
  runCg(tree, ['sync']);
  return openIndex(join(tree, '.codegraph', 'codegraph.db'), { strict: true });
}

function refresh(tree: string, dir: string): number {
  const parsed = readIndex(dir);
  if (
    parsed.problems.length > 0 ||
    (parsed.index.rows.length === 0 && parsed.index.blobs.size === 0)
  ) {
    for (const p of parsed.problems.slice(0, 10)) console.error(`refresh: ${p}`);
    console.error('refresh: no usable index; run bun run dup:index --init');
    return 1;
  }
  const scan = scanTree(tree);
  const d = compareBlobs(parsed.index, scan);
  const db = syncedDb(tree);
  const movedTo = new Set(
    pairMoves(parsed.index.blobs, new Map([...scan].map(([f, b]) => [f, b.slice(0, 12)]))).values(),
  );
  const need = [...d.changed, ...d.added.filter((f) => !movedTo.has(f))];
  const units = unitsOf(db, tree, need);
  const now = new Map<string, FileNow>(
    [...scan].map(([f, blob]) => [f, { blob, units: units.get(f) ?? null }]),
  );
  const { index, report, queue, keyMap } = refreshIndex(parsed.index, now);
  const carry = carryFlows(
    parsed.index.flows,
    buildFlows(index.rows, loadGraph(index.rows, db)),
    keyMap,
  );
  db.close();
  index.flows = carry.flows;
  const before = serialize(parsed.index);
  const trims = trimFlows(index);
  const after = serialize(index);
  if ([...after].every(([n, t]) => before.get(n) === t) && before.size === after.size) {
    console.log(`index fresh: ${parsed.index.blobs.size} files, ${index.flows.length} flows`);
    return 0;
  }
  const files = writeIndex(dir, index);
  console.log(
    `refresh: ${report.movedFiles} moved files, ${report.kept} rows kept, ${report.lowered} lowered, ${report.stubsAdded} stubs added, ${report.dropped} dropped`,
  );
  console.log(
    `refresh: ${index.flows.length} flows, ${carry.report.added} new, ${carry.report.lowered} lowered, ${carry.report.dropped} dropped`,
  );
  for (const t of trims) console.error(`refresh: flow trim ${t.dir} ${t.bytes} bytes`);
  if (totalBytes(files) > CAP_BYTES)
    console.error(`refresh: index is ${totalBytes(files)} bytes, over the ${CAP_BYTES} cap`);
  if (queue.length > 0) {
    console.log(
      `queue: ${queue.length} rows to label (author: run the line; else the close agent)`,
    );
    for (const q of queue) console.log(`  ${q.why} ${q.row.file}:${q.row.line} ${setCommand(q)}`);
  }
  return trims.length > 0 || totalBytes(files) > CAP_BYTES ? 1 : 0;
}

interface SetOptions {
  key: string;
  label: string;
  desc: string;
  generic: boolean;
}

/** Exit code of an invalid label or description, else 0. */
function setProblem(o: SetOptions): number {
  const vocab = loadVocabulary();
  const sets = termSets(vocab, vocab.version);
  const p = parseLabel(o.label, false);
  if (!p || !sets.verbs.has(p.verb) || !sets.objects.has(p.object)) {
    console.error(`set: label ${o.label} is not verb.object[.variant] of the vocabulary`);
    return 2;
  }
  if (o.desc.length === 0 || o.desc.length > MAX_DESC || o.desc !== oneLine(o.desc)) {
    console.error(`set: description must be one line of 1-${MAX_DESC} chars`);
    return 2;
  }
  return 0;
}

function setFlow(dir: string, o: SetOptions): number {
  const bad = setProblem(o);
  if (bad) return bad;
  const parsed = readIndex(dir);
  const key = /~\d+$/.test(o.key) ? o.key : `${o.key}~1`;
  const flow = parsed.index.flows.find((f) => f.entry === key);
  if (!flow) {
    console.error(`set: no flow ${key}; run bun run dup:map:refresh first`);
    return 1;
  }
  const hashes = new Map(rowKeys(parsed.index.rows).map((k, i) => [k, parsed.index.rows[i].hash]));
  Object.assign(flow, {
    label: o.label,
    desc: o.desc,
    src: o.generic ? 'G' : 'F',
    hash: flowHash([flow.entry, ...flow.members], (k) => hashes.get(k) ?? ''),
  });
  writeIndex(dir, parsed.index);
  console.log(`set: flow ${key} ${o.label} (${flow.src})`);
  return 0;
}

function setLabel(tree: string, dir: string, o: SetOptions): number {
  const bad = setProblem(o);
  if (bad) return bad;
  const parsed = readIndex(dir);
  const key = /~\d+$/.test(o.key) ? o.key : `${o.key}~1`;
  const i = rowKeys(parsed.index.rows).indexOf(key);
  if (i < 0) {
    console.error(`set: no row ${key}; run bun run dup:map:refresh first`);
    return 1;
  }
  const row = parsed.index.rows[i];
  const db = syncedDb(tree);
  const units = unitsOf(db, tree, [row.file]).get(row.file) ?? [];
  db.close();
  const n = Number(key.slice(key.lastIndexOf('~') + 1));
  const u = units.filter((x) => x.name === row.symbol)[n - 1];
  if (!u) {
    console.error(`set: unit ${key} is not in the file; run bun run dup:map:refresh first`);
    return 1;
  }
  Object.assign(row, {
    label: o.label,
    desc: o.desc,
    src: o.generic ? 'G' : 'F',
    hash: u.hash,
    line: u.line,
  });
  writeIndex(dir, parsed.index);
  console.log(`set: ${key} ${o.label} (${row.src})`);
  return 0;
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      tree: { type: 'string' },
      dir: { type: 'string' },
      set: { type: 'string' },
      label: { type: 'string' },
      desc: { type: 'string' },
      generic: { type: 'boolean', default: false },
      feature: { type: 'boolean', default: false },
      flow: { type: 'boolean', default: false },
    },
  });
  const tree = resolve(o.tree ?? ROOT);
  const dir = resolve(o.dir ?? defaultDir(tree));
  try {
    if (o.set) {
      if (!o.label || !o.desc || o.generic === o.feature) {
        console.error('set: needs --label, --desc and exactly one of --generic, --feature');
        return 2;
      }
      const set = { key: o.set, label: o.label, desc: o.desc, generic: o.generic ?? false };
      return o.flow ? setFlow(dir, set) : setLabel(tree, dir, set);
    }
    return refresh(tree, dir);
  } catch (e) {
    console.error(`refresh: ${(e as Error).message}`);
    return 2;
  }
}

if (import.meta.main) process.exit(main());
