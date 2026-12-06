import { describe, expect, test } from 'bun:test';
import type { Index, Row, UnitInfo } from './capindex';
import { type FileNow, refreshIndex } from './maprefresh';
import { bodyHash } from './stale';

const h = (c: string) => c.repeat(12);
const unit = (name: string, line: number, hash: string): UnitInfo => ({
  name,
  kind: 'function',
  line,
  end: line + 3,
  hash,
  desc: `stub of ${name}`,
  stub: 's',
});
const row = (file: string, symbol: string, line: number, src: Row['src'], hash: string): Row => ({
  file,
  symbol,
  line,
  label: src === 'd' || src === 's' ? '-' : `parse.${symbol.toLowerCase()}`,
  src,
  hash,
  desc: `desc of ${symbol}`,
});
const index = (blobs: Record<string, string>, rows: Row[]): Index => ({
  vocab: 2,
  blobs: new Map(Object.entries(blobs)),
  rows,
  flows: [],
});
const now = (files: Record<string, FileNow>) => new Map(Object.entries(files));
const find = (i: Index, file: string, symbol: string) =>
  i.rows.filter((r) => r.file === file && r.symbol === symbol);

describe('refreshIndex', () => {
  test('file move only keeps every row and needs no units', () => {
    const old = index({ 'a.ts': h('1') }, [row('a.ts', 'foo', 3, 'G', h('a'))]);
    const r = refreshIndex(old, now({ 'b.ts': { blob: h('1'), units: null } }));
    expect(r.index.rows).toEqual([{ ...old.rows[0], file: 'b.ts' }]);
    expect(r.report.movedFiles).toBe(1);
    expect(r.queue).toEqual([]);
  });

  test('body unchanged, shifted down: src stays upper, line updated', () => {
    const old = index({ 'a.ts': h('1') }, [row('a.ts', 'foo', 3, 'F', h('a'))]);
    const r = refreshIndex(old, now({ 'a.ts': { blob: h('2'), units: [unit('foo', 9, h('a'))] } }));
    expect(r.index.rows[0]).toMatchObject({ src: 'F', line: 9, label: 'parse.foo', hash: h('a') });
  });

  test('body changed, same name: lower src, label and hash kept, queued', () => {
    const old = index({ 'a.ts': h('1') }, [row('a.ts', 'foo', 3, 'G', h('a'))]);
    const r = refreshIndex(old, now({ 'a.ts': { blob: h('2'), units: [unit('foo', 3, h('b'))] } }));
    expect(r.index.rows[0]).toMatchObject({ src: 'g', label: 'parse.foo', hash: h('a') });
    expect(r.queue.map((q) => [q.why, q.key])).toEqual([['lowered', 'a.ts#foo~1']]);
  });

  test('whitespace-only change keeps the hash and the upper src', () => {
    const before = bodyHash(['function foo() {', '  return 1;', '}'], 1, 3);
    const after = bodyHash(['function foo()  {', '', '\treturn 1;', '}'], 1, 4);
    const old = index({ 'a.ts': h('1') }, [row('a.ts', 'foo', 1, 'F', before)]);
    const r = refreshIndex(old, now({ 'a.ts': { blob: h('2'), units: [unit('foo', 1, after)] } }));
    expect(r.index.rows[0].src).toBe('F');
    const renamed = bodyHash(['function bar() {', '  return 1;', '}'], 1, 3, 'bar');
    expect(renamed).toBe(bodyHash(['function foo() {', '  return 1;', '}'], 1, 3, 'foo'));
  });

  test('two same-named units, first removed: the second keeps its own label', () => {
    const first = { ...row('a.ts', 'f', 1, 'G', h('a')), label: 'parse.first' };
    const second = { ...row('a.ts', 'f', 9, 'G', h('b')), label: 'parse.second' };
    const old = index({ 'a.ts': h('1') }, [first, second]);
    const r = refreshIndex(old, now({ 'a.ts': { blob: h('2'), units: [unit('f', 1, h('b'))] } }));
    expect(r.index.rows).toHaveLength(1);
    expect(r.index.rows[0]).toMatchObject({ label: 'parse.second', src: 'G' });
    expect(r.report.dropped).toBe(1);
  });

  test('rename in file with the same body carries the label', () => {
    const old = index({ 'a.ts': h('1') }, [row('a.ts', 'oldName', 1, 'G', h('a'))]);
    const r = refreshIndex(
      old,
      now({ 'a.ts': { blob: h('2'), units: [unit('newName', 1, h('a'))] } }),
    );
    expect(r.index.rows[0]).toMatchObject({ symbol: 'newName', label: 'parse.oldname', src: 'G' });
    expect(r.queue).toEqual([]);
  });

  test('unit moved to another changed file carries the label', () => {
    const old = index({ 'a.ts': h('1'), 'b.ts': h('2') }, [row('a.ts', 'foo', 1, 'F', h('a'))]);
    const r = refreshIndex(
      old,
      now({
        'a.ts': { blob: h('3'), units: [] },
        'b.ts': { blob: h('4'), units: [unit('foo', 5, h('a'))] },
      }),
    );
    expect(find(r.index, 'a.ts', 'foo')).toEqual([]);
    expect(find(r.index, 'b.ts', 'foo')[0]).toMatchObject({
      label: 'parse.foo',
      src: 'F',
      line: 5,
    });
  });

  test('unit deleted and file deleted: rows dropped', () => {
    const old = index({ 'a.ts': h('1'), 'b.ts': h('2') }, [
      row('a.ts', 'foo', 1, 'G', h('a')),
      row('a.ts', 'bar', 5, 'G', h('b')),
      row('b.ts', 'baz', 1, 'F', h('c')),
    ]);
    const r = refreshIndex(old, now({ 'a.ts': { blob: h('3'), units: [unit('foo', 1, h('a'))] } }));
    expect(r.index.rows.map((x) => x.symbol)).toEqual(['foo']);
    expect(r.index.blobs.has('b.ts')).toBe(false);
    expect(r.report.dropped).toBe(2);
  });

  test('stub row regenerates its description and hash, new unit gets a queued stub', () => {
    const old = index({ 'a.ts': h('1') }, [
      { ...row('a.ts', 'foo', 1, 's', h('a')), desc: 'stale text' },
    ]);
    const r = refreshIndex(
      old,
      now({ 'a.ts': { blob: h('2'), units: [unit('foo', 1, h('b')), unit('added', 9, h('c'))] } }),
    );
    expect(r.index.rows[0]).toMatchObject({ desc: 'stub of foo', hash: h('b'), label: '-' });
    expect(r.index.rows[1]).toMatchObject({ symbol: 'added', src: 's' });
    expect(r.queue.map((q) => [q.why, q.key])).toEqual([['new', 'a.ts#added~1']]);
  });
});
