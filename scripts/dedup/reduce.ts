#!/usr/bin/env bun
/**
 * Reduce the inventory (or, with `--from-index <dir>`, the capability index) to clustering input.
 * Usage: bun scripts/dedup/reduce.ts [--db <codegraph.db>] [--from-index <dir>] [--out <dir>]
 * [--samples <n>] [--auto-canon <family|all>]
 * Applies accepted proposals and aliases, groups records by exact label per object family
 * (testdata/reduce/labels-<family>.json) and, with a CodeGraph index, marks wrapper links
 * (testdata/reduce/wraps.json: record id to the record it wraps).
 */
import { Database } from 'bun:sqlite';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { readIndex } from './capindex';
import { dataPath, ROOT, writeJson } from './config';
import {
  type InventoryRecord,
  loadVocabulary,
  parseLabel,
  termSets,
  type Vocabulary,
} from './schema';

const SAMPLES = 3;

/** Labelled index rows as inventory-shaped records, so grouping works on the index too. */
export function recordsFromIndex(dir: string): InventoryRecord[] {
  return readIndex(dir)
    .index.rows.filter((r) => r.label !== '-')
    .map(
      (r) =>
        ({
          id: `${r.file}#${r.symbol}@${r.line}`,
          label: r.label,
          behavior: r.desc,
          generic: r.src === 'G' || r.src === 'g',
        }) as InventoryRecord,
    );
}

export function loadRecords(tree: string = ROOT): InventoryRecord[] {
  return readRecordsDir(dataPath(tree, 'inventory'));
}

/** Records of every `*.jsonl` of an inventory-shaped directory. */
export function readRecordsDir(dir: string): InventoryRecord[] {
  if (!existsSync(dir)) return [];
  const out: InventoryRecord[] = [];
  for (const name of readdirSync(dir)
    .filter((n) => n.endsWith('.jsonl'))
    .sort()) {
    for (const text of readFileSync(resolve(dir, name), 'utf8').split('\n')) {
      if (text.trim() === '') continue;
      const r = JSON.parse(text) as { kind: string };
      if (r.kind !== 'slice-done' && r.kind !== 'file-none') out.push(r as InventoryRecord);
    }
  }
  return out;
}

/** Label after aliases and, when every `+` term is accepted, the record's proposal. */
export function finalLabel(r: InventoryRecord, v: Vocabulary): string {
  let label = r.label;
  const proposed = r.proposed ? parseLabel(r.proposed, true) : null;
  if (r.proposed && proposed) {
    const sets = termSets(v, v.version);
    const [verb, object] = r.proposed.split('.');
    const verbOk = !verb.startsWith('+') || sets.verbs.has(proposed.verb);
    const objectOk = !object.startsWith('+') || sets.objects.has(proposed.object);
    if (verbOk && objectOk) label = r.proposed.replaceAll('+', '');
  }
  const parts = label.split('.');
  parts[0] = v.aliases[parts[0]] ?? parts[0];
  return parts.join('.');
}

function familyOf(object: string, v: Vocabulary): string {
  for (const [family, objects] of Object.entries(v.objects))
    if (objects.includes(object)) return family;
  return v.accepted.find((a) => a.kind === 'object' && a.term === object)?.family ?? 'other';
}

interface LabelGroup {
  label: string;
  verbObject: string;
  count: number;
  generic: number;
  sample: string[];
  ids: string[];
}

export function groupLabels(
  records: readonly InventoryRecord[],
  v: Vocabulary,
  samples: number = SAMPLES,
): Map<string, LabelGroup[]> {
  const byLabel = new Map<string, LabelGroup>();
  for (const r of records) {
    const label = finalLabel(r, v);
    const g = byLabel.get(label) ?? {
      label,
      verbObject: label.split('.').slice(0, 2).join('.'),
      count: 0,
      generic: 0,
      sample: [],
      ids: [],
    };
    g.count += 1;
    g.generic += r.generic ? 1 : 0;
    if (g.sample.length < samples) g.sample.push(r.behavior);
    g.ids.push(r.id);
    byLabel.set(label, g);
  }
  const families = new Map<string, LabelGroup[]>();
  for (const g of byLabel.values()) {
    const family = familyOf(g.verbObject.split('.')[1], v);
    families.set(family, [...(families.get(family) ?? []), g]);
  }
  for (const list of families.values()) {
    list.sort((a, b) => a.verbObject.localeCompare(b.verbObject) || a.label.localeCompare(b.label));
  }
  return families;
}

/** Record A wraps record B when A calls B (CodeGraph `calls`) and both share verb.object. */
export function findWraps(
  records: readonly InventoryRecord[],
  v: Vocabulary,
  db: Database,
): Record<string, string> {
  const key = (file: string, line: number) => `${file}:${line}`;
  const recordAt = new Map(records.map((r) => [key(r.file, r.line), r]));
  const nodeToRecord = new Map<string, InventoryRecord>();
  for (const kind of ['function', 'method', 'component']) {
    for (const n of db
      .query('select id, file_path, start_line from nodes where kind = ?')
      .all(kind) as { id: string; file_path: string; start_line: number }[]) {
      const r = recordAt.get(key(n.file_path, n.start_line));
      if (r) nodeToRecord.set(n.id, r);
    }
  }
  const wraps: Record<string, string> = {};
  const edges = db.query("select source, target from edges where kind = 'calls'").all() as {
    source: string;
    target: string;
  }[];
  for (const e of edges) {
    const a = nodeToRecord.get(e.source);
    const b = nodeToRecord.get(e.target);
    if (!a || !b || a.id === b.id || wraps[a.id]) continue;
    const vo = (r: InventoryRecord) => finalLabel(r, v).split('.').slice(0, 2).join('.');
    if (vo(a) === vo(b)) wraps[a.id] = b.id;
  }
  return wraps;
}

/** One capability per `verb.object` for the families no cluster agent wrote a canon file for. */
function autoCanon(families: Map<string, LabelGroup[]>, want: string, out: string): void {
  for (const [family, groups] of families) {
    if (want !== 'all' && want !== family) continue;
    const path = resolve(out, 'canon', `${family}.json`);
    if (existsSync(path)) continue;
    const byVo = new Map<string, string[]>();
    for (const g of groups) byVo.set(g.verbObject, [...(byVo.get(g.verbObject) ?? []), g.label]);
    const capabilities = [...byVo].map(([name, labels], i) => ({
      id: `K-${family}-${String(i + 1).padStart(2, '0')}`,
      name,
      description: '',
      labels,
      auto: true,
    }));
    writeJson(path, { capabilities, singletons: [] });
    console.log(`reduce: canon ${family}: ${capabilities.length} auto capabilities`);
  }
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      db: { type: 'string' },
      'from-index': { type: 'string' },
      out: { type: 'string' },
      samples: { type: 'string' },
      'auto-canon': { type: 'string' },
    },
  });
  const out = resolve(o.out ?? dataPath(ROOT, 'reduce'));
  const records = o['from-index'] ? recordsFromIndex(resolve(o['from-index'])) : loadRecords();
  if (records.length === 0) {
    console.error('reduce: no records');
    return 1;
  }
  const v = loadVocabulary();
  const families = groupLabels(records, v, o.samples ? Number(o.samples) : SAMPLES);
  for (const [family, groups] of families) {
    writeJson(resolve(out, `labels-${family}.json`), groups);
    console.log(
      `reduce: ${family}: ${groups.length} labels, ${groups.reduce((a, g) => a + g.count, 0)} records`,
    );
  }
  if (o['auto-canon']) autoCanon(families, o['auto-canon'], out);
  if (o.db) {
    const db = new Database(resolve(o.db), { readonly: true });
    const wraps = findWraps(records, v, db);
    writeJson(resolve(out, 'wraps.json'), wraps);
    console.log(`reduce: ${Object.keys(wraps).length} wrapper links`);
  }
  return 0;
}

if (import.meta.main) process.exit(main());
