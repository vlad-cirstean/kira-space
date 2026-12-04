import { afterAll, describe, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { allocate, collect, pickSample } from './audit-sample';

const tree = mkdtempSync(join(tmpdir(), 'audit-sample-'));
afterAll(() => rmSync(tree, { recursive: true, force: true }));

const data = join(tree, 'scripts', 'dedup', 'testdata');
mkdirSync(join(data, 'inventory'), { recursive: true });

const slices = [
  { id: 'S001', pass: 'prod', file: 'a/one.go', model: 'sonnet' },
  { id: 'S002', pass: 'prod', file: 'b/two.ts', model: 'opus' },
  { id: 'T001', pass: 'test', file: 'a/one_test.go', model: 'sonnet' },
];
const entry = (path: string, lang: string, klass: string) => ({
  path,
  class: klass,
  rule: klass,
  lang,
  lines: 100,
});
writeFileSync(
  join(data, 'files.json'),
  JSON.stringify({
    files: [
      entry('a/one.go', 'go', 'prod'),
      entry('b/two.ts', 'ts', 'prod'),
      entry('a/one_test.go', 'go', 'test'),
    ],
  }),
);
writeFileSync(
  join(data, 'manifest.json'),
  JSON.stringify({
    v: 1,
    base: 'abc',
    params: {},
    excluded: [],
    slices: slices.map((s, i) => ({
      id: s.id,
      pass: s.pass,
      stream: 'A',
      lines: 100,
      calibration: i === 0,
      files: [s.file],
    })),
  }),
);
for (const s of slices) {
  const rows = Array.from({ length: 60 }, (_, i) => ({
    id: `${s.file}#f${i}@${i + 1}`,
    kind: 'func',
    file: s.file,
    line: i + 1,
    generic: i % 3 !== 0,
  }));
  rows.push({ kind: 'file-none', file: s.file, reason: 'empty' } as never);
  rows.push({ kind: 'slice-done', slice: s.id, model: s.model } as never);
  writeFileSync(
    join(data, 'inventory', `${s.id}.jsonl`),
    `${rows.map((r) => JSON.stringify(r)).join('\n')}\n`,
  );
}

describe('audit sample', () => {
  const pools = collect(tree);

  test('pools split by category, model and slice class', () => {
    expect([...pools.keys()].sort()).toEqual([
      'file-none|opus:frontend',
      'file-none|sonnet:go',
      'file-none|sonnet:test',
      'generic|opus:frontend',
      'generic|sonnet:go',
      'generic|sonnet:test',
      'specific|opus:frontend',
      'specific|sonnet:go',
      'specific|sonnet:test',
    ]);
    expect(pools.get('generic|sonnet:go')?.length).toBe(40);
  });

  test('default sample meets the targets, capped by pool size, and repeats per seed', () => {
    const a = pickSample(pools, 'seed-1', new Set());
    const count = (c: string) => a.filter((p) => p.category === c).length;
    expect([count('generic'), count('specific'), count('file-none')]).toEqual([40, 20, 3]);
    expect(new Set(a.map((p) => p.id)).size).toBe(a.length);
    expect(pickSample(pools, 'seed-1', new Set())).toEqual(a);
    expect(pickSample(pools, 'seed-2', new Set()).map((p) => p.id)).not.toEqual(a.map((p) => p.id));
  });

  test('a stratum re-sample draws at most 8, 4 and 2 from only that stratum', () => {
    const picks = pickSample(pools, 'seed-1', new Set(['opus:frontend']));
    expect(new Set(picks.map((p) => p.stratum))).toEqual(new Set(['opus:frontend']));
    expect(picks.length).toBe(13);
  });

  test('allocate shares a total over pools, at least one each, never above a pool size', () => {
    expect(allocate([100, 100, 2], 10)).toEqual([5, 4, 1]);
    expect(allocate([0, 5], 3)).toEqual([0, 3]);
  });
});
