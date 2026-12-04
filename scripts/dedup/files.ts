#!/usr/bin/env bun
/**
 * File classification: every tracked file at a base commit gets exactly one class and rule.
 * Usage: bun scripts/dedup/files.ts [--base <rev>] [--db <codegraph.db>]
 * Writes testdata/files.json and prints per-class totals and every `other` file.
 */
import { Database } from 'bun:sqlite';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  byCodepoint,
  countLines,
  dataPath,
  git,
  type Lang,
  langOf,
  ROOT,
  readBlobs,
  resolveRev,
  treeFiles,
} from './config';

export type FileClass = 'prod' | 'test' | 'generated' | 'docs' | 'binary' | 'data' | 'other';
export type FileRule = 'X1' | 'X2' | 'X3' | 'X4' | 'X5' | 'test' | 'prod';

export interface FileEntry {
  path: string;
  class: FileClass;
  rule: FileRule;
  lang: Lang;
  lines: number;
}

const GENERATED_SEGMENTS = new Set(['generated', 'bindings', 'wire', 'gitwire']);
const BINARY_EXT = /\.(?:png|webp|jpe?g|ico|icns|svg|bin|sb|woff2?|golden)$/i;
const DATA_EXT =
  /\.(?:jsonl?|jsonc|tsv|txt|csv|xml|plist|mmd|sum|lock|sha256|pub|gitkeep|keep|webmanifest)$/i;
const SOURCE_EXT =
  /\.(?:go|ts|mts|mjs|js|vue|sql|sh|lua|ya?ml|astro|css|html|proto|fbs|toml|mod)$/i;
const CONFIG_JSON =
  /(?:^|\/)(?:package\.json|tsconfig[^/]*\.json|components\.json)$|^(?:biome|knip)\.json$|^\.jscpd\.json$|^\.mcp\.json$/;
const TEST_FILE = /(?:_test\.go|\.spec\.ts|\.test\.ts|\.shot\.ts)$/;
const TEST_SEGMENTS = new Set([
  'tests',
  'test',
  'testdata',
  'testing',
  '__tests__',
  'fixtures',
  'testutil',
]);
const TEST_PREFIXES = [
  'internal/flowtest/',
  'apps/kira-space/internal/flowharness/',
  'apps/kira-space/internal/ipcfixture/',
  'apps/kira-space/internal/flows/',
  'packages/db-fixtures/',
];
const GENERATED_HEADER = /Code generated .* DO NOT EDIT/;

export interface Verdict {
  class: FileClass;
  rule: FileRule;
}

/**
 * First match wins. `head` is the file's first lines (null skips the header test), `generated` is
 * the CodeGraph generated-file set.
 */
export function classify(
  path: string,
  head: readonly string[] | null,
  generated: ReadonlySet<string>,
): Verdict {
  const segments = path.split('/');
  const dirs = segments.slice(0, -1);
  if (
    path.startsWith('docs/') ||
    /\.mdx?$/i.test(path) ||
    path === 'LICENSE' ||
    path === 'NOTICES.md'
  ) {
    return { class: 'docs', rule: 'X1' };
  }
  if (
    dirs.some((d) => GENERATED_SEGMENTS.has(d)) ||
    path === 'packages/shared/protocol/wire.ts' ||
    path.endsWith('.pb.go') ||
    generated.has(path) ||
    (head?.slice(0, 5).some((l) => GENERATED_HEADER.test(l)) ?? false)
  ) {
    return { class: 'generated', rule: 'X2' };
  }
  if (BINARY_EXT.test(path)) return { class: 'binary', rule: 'X3' };
  const inTestdata = dirs.includes('testdata');
  if (DATA_EXT.test(path) && !CONFIG_JSON.test(path)) return { class: 'data', rule: 'X4' };
  if (inTestdata && !SOURCE_EXT.test(path)) return { class: 'data', rule: 'X4' };
  if (
    TEST_FILE.test(path) ||
    dirs.some((d) => TEST_SEGMENTS.has(d)) ||
    TEST_PREFIXES.some((p) => path.startsWith(p))
  ) {
    return { class: 'test', rule: 'test' };
  }
  const shellHook = path.startsWith('.githooks/') && !/\.[^/]+$/.test(path);
  if (SOURCE_EXT.test(path) || CONFIG_JSON.test(path) || shellHook) {
    return { class: 'prod', rule: 'prod' };
  }
  return { class: 'other', rule: 'X5' };
}

function generatedFromIndex(dbPath: string | undefined): Set<string> {
  if (!dbPath || !existsSync(dbPath)) return new Set();
  const db = new Database(dbPath, { readonly: true });
  try {
    const rows = db.query('select path from files where generated = 1').all() as { path: string }[];
    return new Set(rows.map((r) => r.path));
  } finally {
    db.close();
  }
}

export function buildFileEntries(base: string, generated: ReadonlySet<string>): FileEntry[] {
  const paths = treeFiles(base);
  const blobs = readBlobs(base, paths);
  const out: FileEntry[] = [];
  for (const path of paths) {
    const buf = blobs.get(path);
    const early = classify(path, null, generated);
    // Binary, data and docs files never need their text read for the header test.
    const text =
      buf && early.class !== 'binary' && early.class !== 'data' && early.class !== 'docs'
        ? buf.toString('utf8')
        : '';
    const head = text === '' ? null : text.split('\n', 5);
    const v = classify(path, head, generated);
    const lines = v.class === 'binary' || !buf ? 0 : countLines(text || buf.toString('utf8'));
    out.push({ path, class: v.class, rule: v.rule, lang: langOf(path), lines });
  }
  return out.sort((a, b) => byCodepoint(a.path, b.path));
}

function main(): void {
  const { values: o } = parseArgs({
    options: { base: { type: 'string', default: 'HEAD' }, db: { type: 'string' } },
  });
  const base = resolveRev(o.base ?? 'HEAD');
  const db = o.db ? resolve(o.db) : undefined;
  const entries = buildFileEntries(base, generatedFromIndex(db));
  // One entry per line keeps the committed file small.
  const rows = entries.map((e) => JSON.stringify(e)).join(',\n');
  mkdirSync(dirname(dataPath(ROOT, 'files.json')), { recursive: true });
  writeFileSync(dataPath(ROOT, 'files.json'), `{"base":"${base}","files":[\n${rows}\n]}\n`);

  const totals = new Map<string, { files: number; lines: number }>();
  for (const e of entries) {
    const key = `${e.class.padEnd(9)} ${e.lang}`;
    const t = totals.get(key) ?? { files: 0, lines: 0 };
    t.files += 1;
    t.lines += e.lines;
    totals.set(key, t);
  }
  console.log(`files.ts: base ${base} (${git(['rev-parse', '--short', base]).trim()})`);
  console.log(`files.ts: ${entries.length} tracked files${db ? `, index ${db}` : ', no index'}`);
  for (const [key, t] of [...totals].sort()) {
    console.log(
      `  ${key.padEnd(18)} ${String(t.files).padStart(6)} files ${String(t.lines).padStart(8)} lines`,
    );
  }
  const other = entries.filter((e) => e.class === 'other');
  console.log(`files.ts: ${other.length} unclassified (X5), review:`);
  for (const e of other) console.log(`  ${e.path}`);
}

if (import.meta.main) main();
