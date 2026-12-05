#!/usr/bin/env bun
/**
 * Ranked capability index over SQLite FTS5 (`porter unicode61`, identifier-split text).
 *   bun scripts/dedup/find.ts --build <tree> --out <dir> [--layer map|stub]
 *   bun scripts/dedup/find.ts --index <dir> <words...>
 * `--build` indexes every source unit of the tree (stub rows from CodeGraph: name words, signature,
 * first doc sentence, path words); layer `map` replaces rows of mapped symbols with AI rows (label,
 * behavior, edge text), taken from the inventory records. Index lives in <dir>/index.sqlite.
 */
import { Database } from 'bun:sqlite';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { git } from './config';
import { finalLabel, loadRecords } from './reduce';
import { type InventoryRecord, loadVocabulary } from './schema';
import { fileUnits } from './skeleton';
import { SOURCE } from './stale';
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
const SKIP_PATH = /(^|\/)(node_modules|dist|build|testdata|\.codegraph|vendor)\//;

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

/** AI record for a unit: exact id, else the same-order record of a same-named symbol in the file.
 * */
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

function main(): number {
  const { values: o, positionals } = parseArgs({
    options: {
      build: { type: 'string' },
      out: { type: 'string' },
      layer: { type: 'string', default: 'map' },
      index: { type: 'string' },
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
  console.error(
    'usage: find.ts --build <tree> --out <dir> [--layer map|stub] | --index <dir> <words...>',
  );
  return 2;
}

if (import.meta.main) process.exit(main());
