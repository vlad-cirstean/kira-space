#!/usr/bin/env bun
/**
 * LOC report by area, language and class. Usage: bun scripts/dedup/loc.ts
 * Reads testdata/files.json, writes testdata/loc.json and a markdown report under the plans.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { commentText } from '../check-conventions';
import { areaOf, dataPath, ROOT, readBlobs, readJson, writeJson } from './config';
import type { FileEntry } from './files';

export interface LocRow {
  area: string;
  lang: string;
  class: string;
  files: number;
  total: number;
  blank: number;
  comment: number;
  code: number;
}

const REPORT_PATH = join(ROOT, 'docs', 'v0.3.30', 'plans', 'P807-loc.md');

/** Lines holding only a comment; a trailing comment after code stays code. */
export function commentOnly(path: string, line: string): boolean {
  if (/\.(?:toml)$/.test(path)) return /^\s*#/.test(line);
  if (/\.lua$/.test(path)) return /^\s*--/.test(line);
  return commentText(path, line) === line;
}

export function countKinds(path: string, text: string): { blank: number; comment: number } {
  let blank = 0;
  let comment = 0;
  const lines = text.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  for (const line of lines) {
    if (line.trim() === '') blank += 1;
    else if (commentOnly(path, line)) comment += 1;
  }
  return { blank, comment };
}

export function buildRows(
  entries: readonly FileEntry[],
  read: (path: string) => string | null,
): LocRow[] {
  const rows = new Map<string, LocRow>();
  for (const e of entries) {
    if (e.class === 'binary') continue;
    const text = read(e.path);
    if (text === null) continue;
    const { blank, comment } = countKinds(e.path, text);
    const area = areaOf(e.path);
    const key = `${area}\0${e.lang}\0${e.class}`;
    const row = rows.get(key) ?? {
      area,
      lang: e.lang,
      class: e.class,
      files: 0,
      total: 0,
      blank: 0,
      comment: 0,
      code: 0,
    };
    row.files += 1;
    row.total += e.lines;
    row.blank += blank;
    row.comment += comment;
    row.code += e.lines - blank - comment;
    rows.set(key, row);
  }
  return [...rows.values()].sort(
    (a, b) => a.area.localeCompare(b.area) || a.lang.localeCompare(b.lang),
  );
}

function sum(rows: readonly LocRow[], pick: (r: LocRow) => boolean) {
  const t = { files: 0, total: 0, blank: 0, comment: 0, code: 0 };
  for (const r of rows) {
    if (!pick(r)) continue;
    t.files += r.files;
    t.total += r.total;
    t.blank += r.blank;
    t.comment += r.comment;
    t.code += r.code;
  }
  return t;
}

const n = (v: number) => v.toLocaleString('en-US');

export function renderReport(base: string, rows: readonly LocRow[]): string {
  const out: string[] = [
    '# P807 LOC baseline',
    '',
    `Base \`${base}\`. Written by \`bun scripts/dedup/loc.ts\`; do not edit by hand.`,
    '',
    '## Totals by class and language',
    '',
    '| Class | Lang | Files | Lines | Code | Comment | Blank |',
    '|-------|------|------:|------:|-----:|--------:|------:|',
  ];
  const classes = ['prod', 'test', 'generated', 'docs', 'data', 'other'];
  for (const c of classes) {
    const langs = [...new Set(rows.filter((r) => r.class === c).map((r) => r.lang))].sort();
    for (const l of langs) {
      const t = sum(rows, (r) => r.class === c && r.lang === l);
      out.push(
        `| ${c} | ${l} | ${n(t.files)} | ${n(t.total)} | ${n(t.code)} | ${n(t.comment)} | ${n(t.blank)} |`,
      );
    }
    const t = sum(rows, (r) => r.class === c);
    if (t.files > 0) {
      out.push(
        `| **${c}** | all | ${n(t.files)} | ${n(t.total)} | ${n(t.code)} | ${n(t.comment)} | ${n(t.blank)} |`,
      );
    }
  }
  out.push('', '## Top 30 prod areas by lines', '');
  out.push(
    '| Area | Files | Lines | Code | Comment | Blank |',
    '|------|------:|------:|-----:|--------:|------:|',
  );
  const byArea = new Map<string, LocRow>();
  for (const r of rows.filter((x) => x.class === 'prod')) {
    const a = byArea.get(r.area) ?? {
      ...r,
      lang: 'all',
      files: 0,
      total: 0,
      blank: 0,
      comment: 0,
      code: 0,
    };
    a.files += r.files;
    a.total += r.total;
    a.blank += r.blank;
    a.comment += r.comment;
    a.code += r.code;
    byArea.set(r.area, a);
  }
  for (const a of [...byArea.values()].sort((x, y) => y.total - x.total).slice(0, 30)) {
    out.push(
      `| \`${a.area}\` | ${n(a.files)} | ${n(a.total)} | ${n(a.code)} | ${n(a.comment)} | ${n(a.blank)} |`,
    );
  }
  out.push(
    '',
    '## Method',
    '',
    'Classes come from `scripts/dedup/files.ts`. Area: first 4 path segments under `apps/`, else the first 2.',
    'Lines count newline-terminated lines plus an unterminated last line.',
    'Comment-only: `commentText` from `scripts/check-conventions.ts` (`//`, `/*`, `*`, `<!--`, `#` for',
    'shell, YAML and toml, `--` for SQL and Lua). A trailing comment after code stays code.',
    'Block-comment inner lines without a leading `*` count as code.',
    '',
  );
  return out.join('\n');
}

function main(): void {
  const { base, files } = readJson<{ base: string; files: FileEntry[] }>(
    dataPath(ROOT, 'files.json'),
  );
  const nonBinary = files.filter((f) => f.class !== 'binary').map((f) => f.path);
  const blobs = readBlobs(base, nonBinary);
  const rows = buildRows(files, (p) => blobs.get(p)?.toString('utf8') ?? null);
  writeJson(dataPath(ROOT, 'loc.json'), { base, rows });
  mkdirSync(dirname(REPORT_PATH), { recursive: true });
  writeFileSync(REPORT_PATH, renderReport(base, rows));
  for (const c of ['prod', 'test', 'generated', 'docs']) {
    const t = sum(rows, (r) => r.class === c);
    console.log(
      `loc: ${c.padEnd(9)} ${n(t.files)} files ${n(t.total)} lines (code ${n(t.code)}, comment ${n(t.comment)}, blank ${n(t.blank)})`,
    );
  }
  console.log(`loc: wrote ${REPORT_PATH}`);
}

if (import.meta.main) main();
